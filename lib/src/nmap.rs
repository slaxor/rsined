//! nmap's XML output (`-oX -`), read while nmap is still writing it, so
//! hosts appear on the page as they are found.

use std::net::IpAddr;
use std::ops::RangeInclusive;
use std::str::FromStr;

use quick_xml::events::{BytesStart, Event as Xml};
use quick_xml::{Reader, XmlVersion};

use crate::page::{Coverage, Found, Hop, Host, Mac, Os, Port, Script};

/// Something nmap reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// What it is doing, and how much of that is done.
    Progress {
        task: String,
        percent: u8,
    },
    Found(Box<Found>),
    /// It ran to the end.
    Finished {
        time: String,
        summary: String,
    },
}

/// Reads nmap's XML in the pieces it comes in.
#[derive(Default)]
pub struct Parser {
    state: State,
    /// The start of a tag whose end is still to come.
    rest: Vec<u8>,
}

impl Parser {
    /// Reads on, and returns what nmap reports there. Tags are read
    /// once they are whole; nmap writes no `>` inside one.
    pub fn feed(&mut self, xml: &[u8]) -> Result<Vec<Event>, String> {
        self.rest.extend(xml);
        let whole = self.rest.iter().rposition(|b| *b == b'>');
        let rest = self.rest.split_off(whole.map_or(0, |at| at + 1));
        let tags = std::mem::replace(&mut self.rest, rest);
        self.state.read(&tags)
    }
}

/// An element, its attributes read by name.
struct Element<'a>(&'a BytesStart<'a>);

impl Element<'_> {
    /// The attribute, empty if it is missing or garbled.
    fn text(&self, name: &str) -> String {
        self.0
            .try_get_attribute(name)
            .ok()
            .flatten()
            .and_then(|a| a.normalized_value(XmlVersion::Implicit1_0).ok())
            .map(|value| value.into_owned())
            .unwrap_or_default()
    }

    fn value<T: FromStr>(&self, name: &str) -> Option<T> {
        self.text(name).parse().ok()
    }
}

/// What was read so far of the host being read.
#[derive(Default)]
struct State {
    covered: Coverage,
    host: Option<Reading>,
}

#[derive(Default)]
struct Reading {
    addr: Option<IpAddr>,
    state: String,
    host: Host,
    in_port: bool,
    /// nmap lists ports it saw closed only for hosts it scanned ports of.
    ports_scanned: bool,
}

impl State {
    fn read(&mut self, tags: &[u8]) -> Result<Vec<Event>, String> {
        let mut reader = Reader::from_reader(tags);
        // What an end tag ends may have come in an earlier piece.
        reader.config_mut().allow_unmatched_ends = true;
        let mut events = Vec::new();
        let mut buffer = Vec::new();
        loop {
            let event = match reader.read_event_into(&mut buffer) {
                Err(e) => return Err(format!("nmap's output: {e}")),
                Ok(Xml::Eof) => return Ok(events),
                Ok(Xml::Start(e) | Xml::Empty(e)) => self.element(&Element(&e)),
                Ok(Xml::End(e)) => self.end(e.name().as_ref()),
                Ok(_) => None,
            };
            events.extend(event);
            buffer.clear();
        }
    }

    fn element(&mut self, e: &Element) -> Option<Event> {
        match (e.0.name().as_ref(), &mut self.host) {
            ("scaninfo", _) => self.covered.extend(coverage(e)),
            ("taskprogress", _) => {
                return Some(Event::Progress {
                    task: e.text("task"),
                    percent: e.value::<f32>("percent").unwrap_or(0.0) as u8,
                });
            }
            ("finished", _) => {
                return Some(Event::Finished {
                    time: e.text("timestr"),
                    summary: e.text("summary"),
                });
            }
            ("host", _) => self.host = Some(Reading::default()),
            (name, Some(reading)) => reading.element(name, e),
            _ => {}
        }
        None
    }

    fn end(&mut self, name: &str) -> Option<Event> {
        match name {
            "port" => {
                if let Some(reading) = &mut self.host {
                    reading.in_port = false;
                }
                None
            }
            "host" => self.host.take()?.found(&self.covered),
            _ => None,
        }
    }
}

impl Reading {
    fn element(&mut self, name: &str, e: &Element) {
        match name {
            "status" => self.state = e.text("state"),
            "address" => self.address(e),
            "hostname" => self.name(e.text("name")),
            "ports" => self.ports_scanned = true,
            "port" => self.port(e),
            "state" => self.with_port(|port| port.state = e.text("state")),
            "service" => self.service(e),
            "script" => self.script(e),
            "osmatch" => self.host.os.push(Os {
                name: e.text("name"),
                accuracy: e.value("accuracy").unwrap_or(0),
            }),
            "osclass" => self.device(e.text("type")),
            "hop" => self.hop(e),
            _ => {}
        }
    }

    fn address(&mut self, e: &Element) {
        if e.text("addrtype") == "mac" {
            self.host.mac = Some(Mac {
                addr: e.text("addr"),
                vendor: e.text("vendor"),
            });
        } else {
            self.addr = self.addr.or(e.value("addr"));
        }
    }

    fn name(&mut self, name: String) {
        if !name.is_empty() && !self.host.names.contains(&name) {
            self.host.names.push(name);
        }
    }

    /// nmap orders its guesses, the best one first.
    fn device(&mut self, device: String) {
        if !device.is_empty() {
            self.host.device.get_or_insert(device);
        }
    }

    fn port(&mut self, e: &Element) {
        self.in_port = true;
        self.host.ports.push(Port {
            number: e.value("portid").unwrap_or(0),
            protocol: e.text("protocol"),
            ..Port::default()
        });
    }

    fn with_port(&mut self, change: impl FnOnce(&mut Port)) {
        if self.in_port
            && let Some(port) = self.host.ports.last_mut()
        {
            change(port);
        }
    }

    fn service(&mut self, e: &Element) {
        self.device(e.text("devicetype"));
        self.with_port(|port| {
            let tunnel = e.text("tunnel");
            let name = e.text("name");
            port.service = if tunnel.is_empty() {
                name
            } else {
                format!("{tunnel}/{name}")
            };
            port.version = ["product", "version", "extrainfo"]
                .map(|attribute| e.text(attribute))
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
        });
    }

    fn script(&mut self, e: &Element) {
        let script = Script {
            id: e.text("id"),
            output: e.text("output"),
        };
        if self.in_port {
            self.with_port(|port| port.scripts.push(script));
        } else {
            self.host.scripts.push(script);
        }
    }

    fn hop(&mut self, e: &Element) {
        if let Some(addr) = e.value("ipaddr") {
            self.host.route.push(Hop {
                addr,
                name: Some(e.text("host")).filter(|name| !name.is_empty()),
            });
        }
    }

    fn found(self, covered: &Coverage) -> Option<Event> {
        Some(Event::Found(Box::new(Found {
            addr: self.addr?,
            state: self.state,
            host: self.host,
            covered: if self.ports_scanned {
                covered.clone()
            } else {
                Coverage::new()
            },
        })))
    }
}

/// `<scaninfo protocol="tcp" services="22,80,8000-8100"/>`.
fn coverage(e: &Element) -> Coverage {
    let protocol = e.text("protocol");
    e.text("services")
        .split(',')
        .filter_map(range)
        .map(|range| (protocol.clone(), range))
        .collect()
}

fn range(text: &str) -> Option<RangeInclusive<u16>> {
    let (first, last) = text.split_once('-').unwrap_or((text, text));
    Some(first.parse().ok()?..=last.parse().ok()?)
}

#[cfg(test)]
mod tests;
