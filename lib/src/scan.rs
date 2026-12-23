//! A running nmap: natively a process, in the browser through
//! wimp-agent (see [`wimp::program`]). It stops when dropped.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::net::IpAddr;

use ipnet::IpNet;
use wimp::program::{self, Program, Running};

use crate::nmap::{Event, Parser};
use crate::page::Node;
use crate::profiles::{Profiles, options_of};

/// Its name in wimp-agent's rules.
const NMAP: &str = "nmap";
/// nmap reports as XML, and how far it is once a second.
const REPORT: [&str; 4] = ["-oX", "-", "--stats-every", "1s"];
const IPV6: &str = "-6";
/// What the agent tells the user before the first scan.
const TOLD: &str = "why = to find the devices on your network\n\
    does = it contacts the addresses this page names and lists what answers.\n";
/// The widest of the machine's own networks to propose for discovery:
/// container and overlay networks are often a /16.
const WIDEST: u8 = 20;

/// What to scan and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub options: String,
    /// Networks, addresses, host names, nmap's own notations.
    pub targets: Vec<String>,
}

/// What a scan sends back.
#[derive(Debug)]
pub enum Message {
    Event(Event),
    /// nmap has ended; an error is nmap's own words.
    Ended(Result<(), String>),
}

/// A scan under way.
pub struct Scan {
    pub order: Order,
    /// What it is doing, for the status line.
    pub progress: String,
    /// The hosts reported so far.
    pub seen: BTreeSet<IpAddr>,
    running: Running,
    parser: Parser,
    finished: bool,
    complaints: Vec<u8>,
}

impl Order {
    /// An order from what the user typed.
    pub fn new(targets: &str, options: &str) -> Result<Order, String> {
        options_of(options)?;
        let targets: Vec<String> = targets.split_whitespace().map(Into::into).collect();
        if targets.is_empty() {
            return Err("Name a network or host to scan".into());
        }
        match targets.iter().find(|t| !is_target(t)) {
            Some(bad) => Err(format!("{bad:?} is not a network, address or host name")),
            None => Ok(Order {
                options: options.trim().into(),
                targets,
            }),
        }
    }

    /// The targets the page can hold: networks and addresses.
    pub fn nodes(&self) -> Vec<Node> {
        self.targets.iter().filter_map(|t| node(t)).collect()
    }

    /// Whether the options keep nmap from looking at every target.
    pub fn leaves_out_some(&self) -> bool {
        self.options.contains("--exclude")
    }

    /// nmap's arguments.
    fn arguments(&self) -> Result<Vec<String>, String> {
        let mut arguments: Vec<String> = REPORT.map(Into::into).into();
        arguments.extend(options_of(&self.options)?);
        if self.targets.iter().any(|t| t.contains(':')) && !arguments.iter().any(|a| a == IPV6) {
            arguments.push(IPV6.into());
        }
        arguments.extend(self.targets.iter().cloned());
        Ok(arguments)
    }
}

impl std::fmt::Display for Order {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "nmap {} {}", self.options, self.targets.join(" "))
    }
}

impl Scan {
    /// Runs `command` (nmap, or what leads to it) for `order`. The views
    /// are woken whenever [`Scan::messages`] has more.
    pub fn start(command: &[String], order: Order) -> Result<Scan, String> {
        let running = Program::new(NMAP)
            .command(command.iter().cloned())
            .args(order.arguments()?)
            .start()
            .map_err(|e| e.to_string())?;
        Ok(Scan {
            order,
            progress: "running".into(),
            seen: BTreeSet::new(),
            running,
            parser: Parser::default(),
            finished: false,
            complaints: Vec::new(),
        })
    }

    /// What arrived since the last call.
    pub fn messages(&mut self) -> Vec<Message> {
        let events = self.running.events();
        events.into_iter().flat_map(|e| self.message(e)).collect()
    }

    fn message(&mut self, event: program::Event) -> Vec<Message> {
        match event {
            program::Event::Out(xml) => match self.parser.feed(&xml) {
                Ok(events) => {
                    self.finished |= events.iter().any(|e| matches!(e, Event::Finished { .. }));
                    events.into_iter().map(Message::Event).collect()
                }
                Err(e) => {
                    self.complaints.extend(e.into_bytes());
                    Vec::new()
                }
            },
            program::Event::Err(text) => {
                self.complaints.extend(text);
                Vec::new()
            }
            program::Event::Output(_) => Vec::new(),
            program::Event::Ended(_) if self.finished => vec![Message::Ended(Ok(()))],
            program::Event::Ended(result) => vec![Message::Ended(Err(self.failure(result)))],
        }
    }

    /// Why nmap did not get to its end: what it said, before how it
    /// ended.
    fn failure(&self, result: Result<(), String>) -> String {
        let complaints = String::from_utf8_lossy(&self.complaints);
        let complaints: Vec<&str> = complaints
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && *line != "QUITTING!")
            .collect();
        match result {
            _ if !complaints.is_empty() => complaints.join(" "),
            Err(e) => e,
            Ok(()) => "it ended early".into(),
        }
    }

    /// Whether `node` is among the targets.
    pub fn is_on(&self, node: &Node) -> bool {
        self.order.nodes().contains(node)
    }
}

/// The rule for wimp-agent that lets the browser version run the scans
/// in `profiles`, and only those. The bundled scans need none: the agent
/// has them.
pub fn agent_section(profiles: &Profiles) -> String {
    let command = profiles.command.iter().map(|word| quoted(word));
    let command = command.collect::<Vec<_>>().join(" ");
    let mut section = format!("[{NMAP}]\n{TOLD}run = direct\ncommand = {command}\n");
    for scan in &profiles.scans {
        let report = REPORT.join(" ");
        writeln!(
            section,
            "call = {report} {} [{IPV6}] {{targets}}",
            scan.options
        )
        .expect("writing to a String");
    }
    section
}

/// `word` as [`options_of`] reads it back.
fn quoted(word: &str) -> String {
    shlex::try_quote(word).map_or_else(|_| word.into(), Into::into)
}

/// Letters, digits and what nmap's target notations need. A leading
/// dash would make it an option.
fn is_target(text: &str) -> bool {
    !text.starts_with('-')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".:/,-_*%".contains(c))
}

/// The network or address `target` stands for, if it is just that.
fn node(target: &str) -> Option<Node> {
    if let Ok(addr) = target.parse() {
        return Some(Node::Host(addr));
    }
    let net = target.parse::<IpNet>().ok()?.trunc();
    Some(if net.prefix_len() == net.max_prefix_len() {
        Node::Host(net.addr())
    } else {
        Node::Network(net)
    })
}

/// The networks this machine is in, to propose for discovery.
#[cfg(not(target_arch = "wasm32"))]
pub fn own_networks() -> Vec<IpNet> {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
    let nets: BTreeSet<IpNet> = interfaces
        .into_iter()
        .filter_map(|interface| match interface.addr {
            if_addrs::IfAddr::V4(v4) => IpNet::with_netmask(v4.ip.into(), v4.netmask.into()).ok(),
            if_addrs::IfAddr::V6(_) => None,
        })
        .filter(is_proposed)
        .map(|net| net.trunc())
        .collect();
    nets.into_iter().collect()
}

/// A page in the browser cannot tell.
#[cfg(target_arch = "wasm32")]
pub fn own_networks() -> Vec<IpNet> {
    Vec::new()
}

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn is_proposed(net: &IpNet) -> bool {
    let IpNet::V4(v4) = net else {
        return false;
    };
    let addr = v4.addr();
    !addr.is_loopback()
        && !addr.is_link_local()
        && (WIDEST..net.max_prefix_len()).contains(&net.prefix_len())
}

#[cfg(test)]
mod tests;
