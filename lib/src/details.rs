//! What the details pane says about a node, line by line.

use std::net::IpAddr;

use ipnet::IpNet;
use wimp::palette::{ARMY_GREEN, BLACK, DARK_BLUE, GREY4, RED};

use crate::page::{Host, Network, Node, Page, Past, Port, Script};

const INDENT: usize = 2;
/// nmap's further guesses are rarely of use.
const OS_GUESSES: usize = 3;
/// Fewer characters than this are not worth wrapping to.
const NARROWEST: usize = 8;

/// A line of text and its colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub ink: u32,
}

/// Lines as they are written, wrapped to a width.
struct Text {
    lines: Vec<Line>,
    width: usize,
}

/// Everything about `node` in lines of at most `width` characters.
pub fn of(page: &Page, node: &Node, width: usize) -> Vec<Line> {
    let mut text = Text {
        lines: Vec::new(),
        width: width.max(NARROWEST),
    };
    match node {
        Node::Network(net) => {
            if let Some(network) = page.networks.get(net) {
                text.network(page, *net, network);
            }
        }
        Node::Host(addr) => {
            if let Some(host) = page.hosts.get(addr) {
                text.host(*addr, host);
            }
        }
    }
    text.lines
}

impl Text {
    /// Adds `text`, its own line breaks kept and long lines wrapped.
    fn add(&mut self, indent: usize, ink: u32, text: &str) {
        let width = self.width.saturating_sub(indent).max(NARROWEST);
        for line in text.trim_matches('\n').lines() {
            let clean: String = line
                .trim_end()
                .chars()
                .filter(|c| !c.is_control())
                .collect();
            for piece in wrap(&clean, width) {
                self.lines.push(Line {
                    text: " ".repeat(indent) + &piece,
                    ink,
                });
            }
        }
    }

    /// Starts a section.
    fn heading(&mut self, text: &str) {
        self.lines.push(Line {
            text: String::new(),
            ink: BLACK,
        });
        self.add(0, DARK_BLUE, text);
    }

    fn network(&mut self, page: &Page, net: IpNet, network: &Network) {
        self.add(0, BLACK, &net.to_string());
        let members: Vec<&Host> = page
            .hosts
            .iter()
            .filter(|(addr, _)| page.home(**addr) == Some(net))
            .map(|(_, host)| host)
            .collect();
        let up = members.iter().filter(|host| host.up).count();
        self.add(0, BLACK, &format!("{} hosts, {up} up", members.len()));
        self.scans(&network.scans);
    }

    fn host(&mut self, addr: IpAddr, host: &Host) {
        self.add(0, BLACK, &addr.to_string());
        if !host.up {
            self.add(0, RED, "no answer to the last scan");
        }
        for name in &host.names {
            self.add(0, BLACK, name);
        }
        if let Some(mac) = &host.mac {
            self.add(0, BLACK, format!("{} {}", mac.addr, mac.vendor).trim());
        }
        if let Some(device) = &host.device {
            self.add(0, BLACK, device);
        }
        if !host.os.is_empty() {
            self.heading("Operating system");
            for os in host.os.iter().take(OS_GUESSES) {
                self.add(0, BLACK, &format!("{:>3}% {}", os.accuracy, os.name));
            }
        }
        if !host.ports.is_empty() {
            self.heading("Ports");
            host.ports.iter().for_each(|port| self.port(port));
        }
        if !host.scripts.is_empty() {
            self.heading("Scripts");
            self.scripts(0, &host.scripts);
        }
        if !host.route.is_empty() {
            self.heading("Route");
            for (i, hop) in host.route.iter().enumerate() {
                let name = hop.name.as_deref().unwrap_or_default();
                self.add(0, BLACK, &format!("{} {} {name}", i + 1, hop.addr));
            }
        }
        self.scans(&host.scans);
    }

    fn port(&mut self, port: &Port) {
        let id = format!("{}/{}", port.number, port.protocol);
        let (ink, state) = match port.state.as_str() {
            "open" => (ARMY_GREEN, ""),
            other => (GREY4, other),
        };
        let line = format!("{id:<9} {} {state}", port.service);
        self.add(0, ink, &line);
        self.add(INDENT, BLACK, &port.version);
        self.scripts(INDENT, &port.scripts);
    }

    fn scripts(&mut self, indent: usize, scripts: &[Script]) {
        for script in scripts {
            self.add(indent, GREY4, &script.id);
            self.add(indent + INDENT, BLACK, &script.output);
        }
    }

    fn scans(&mut self, scans: &[Past]) {
        if scans.is_empty() {
            return;
        }
        self.heading("Scans");
        for scan in scans.iter().rev() {
            self.add(0, BLACK, &scan.finished);
            self.add(INDENT, GREY4, &format!("nmap {}", scan.options));
        }
    }
}

/// `line` in pieces of at most `width` characters, broken between words
/// where it can be. Spaces at its start stay.
pub fn wrap(line: &str, width: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest: Vec<char> = line.chars().collect();
    while rest.len() > width {
        let words_start = rest.iter().position(|c| *c != ' ').unwrap_or(0);
        let space = rest[..=width].iter().rposition(|c| *c == ' ');
        let (end, next) = match space {
            Some(at) if at > words_start => (at, at + 1),
            _ => (width, width),
        };
        pieces.push(rest[..end].iter().collect());
        rest.drain(..next);
    }
    pieces.push(rest.into_iter().collect());
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn a_host_in_full() {
        let addr: IpAddr = [10, 0, 0, 1].into();
        let host = Host {
            up: true,
            names: vec!["gw.lan".into()],
            ports: vec![
                Port {
                    number: 22,
                    protocol: "tcp".into(),
                    state: "open".into(),
                    service: "ssh".into(),
                    version: "OpenSSH 9.6".into(),
                    scripts: vec![Script {
                        id: "banner".into(),
                        output: "\n  SSH-2.0\r\n  second".into(),
                    }],
                },
                Port {
                    number: 80,
                    protocol: "tcp".into(),
                    state: "filtered".into(),
                    service: "http".into(),
                    ..Port::default()
                },
            ],
            scans: vec![Past {
                options: "-sV".into(),
                finished: "Wed Dec 23".into(),
            }],
            ..Host::default()
        };
        let page = Page {
            hosts: [(addr, host)].into(),
            ..Page::default()
        };
        assert_eq!(
            text(&of(&page, &Node::Host(addr), 40)),
            [
                "10.0.0.1",
                "gw.lan",
                "",
                "Ports",
                "22/tcp    ssh",
                "  OpenSSH 9.6",
                "  banner",
                "      SSH-2.0",
                "      second",
                "80/tcp    http filtered",
                "",
                "Scans",
                "Wed Dec 23",
                "  nmap -sV",
            ]
        );
    }

    #[test]
    fn long_lines_break_between_words() {
        let cases: [(&str, &[&str]); 6] = [
            ("", &[""]),
            ("fits just", &["fits just"]),
            ("breaks at a space", &["breaks at", "a space"]),
            ("exactly 10 here", &["exactly 10", "here"]),
            ("unbreakable!", &["unbreakabl", "e!"]),
            ("    indented", &["    indent", "ed"]),
        ];
        for (line, want) in cases {
            assert_eq!(wrap(line, 10), want, "{line:?}");
        }
    }

    #[test]
    fn a_network_counts_its_own_hosts() {
        let net: IpNet = "10.0.0.0/24".parse().expect("a network");
        let up = Host {
            up: true,
            ..Host::default()
        };
        let page = Page {
            networks: [(net, Network::default())].into(),
            hosts: [
                ([10, 0, 0, 1].into(), up.clone()),
                ([10, 0, 0, 2].into(), Host::default()),
                ([10, 0, 1, 1].into(), up),
            ]
            .into(),
        };
        let lines = of(&page, &Node::Network(net), 40);
        assert_eq!(text(&lines), ["10.0.0.0/24", "2 hosts, 1 up"]);
    }
}
