//! A page: the networks and hosts found so far, what is known about
//! them and where the user put them. It is what scans add to and what a
//! file holds, as JSON.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::net::IpAddr;
use std::ops::RangeInclusive;

use ipnet::IpNet;
use serde::{Deserialize, Serialize};

/// The version of the file format this program writes.
const FORMAT: u32 = 1;

/// A position on the page, in pixels from its top left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// Something on the page that can be selected, moved and scanned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Node {
    Network(IpNet),
    Host(IpAddr),
}

/// The address as nmap takes it for a target.
impl fmt::Display for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Node::Network(net) => net.fmt(f),
            Node::Host(addr) => addr.fmt(f),
        }
    }
}

/// A finished scan: nmap's options and when it was done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Past {
    pub options: String,
    pub finished: String,
}

/// A network, drawn as a bus with its hosts below.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Network {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Where the user put it; None leaves it to [`crate::map`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Point>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scans: Vec<Past>,
}

/// A host and everything scans found out about it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Host {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Where the user put it; None leaves it to [`crate::map`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Point>,
    /// Whether the last scan covering it got an answer.
    pub up: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mac: Option<Mac>,
    /// What nmap takes it for: "router", "printer", "general purpose".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub os: Vec<Os>,
    /// By number, then protocol.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<Port>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<Script>,
    /// The way there, nearest hop first, the host itself last.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub route: Vec<Hop>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scans: Vec<Past>,
}

/// A hardware address, with the maker's name if nmap knows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mac {
    pub addr: String,
    pub vendor: String,
}

/// An operating system the host may be running.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Os {
    pub name: String,
    /// In percent.
    pub accuracy: u8,
}

/// A port nmap mentions: not one of many that are all closed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Port {
    pub number: u16,
    pub protocol: String,
    /// "open", "filtered", "open|filtered", ...
    pub state: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub service: String,
    /// Product, version and the like, as one line.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub version: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<Script>,
}

/// What an nmap script reported.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Script {
    pub id: String,
    pub output: String,
}

/// A router on the way to a host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hop {
    pub addr: IpAddr,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// The ports a scan looked at, by protocol.
pub type Coverage = Vec<(String, RangeInclusive<u16>)>;

/// One host as a scan reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub addr: IpAddr,
    /// nmap's word for it: "up", "down", or "unknown" in a list scan.
    pub state: String,
    pub host: Host,
    pub covered: Coverage,
}

/// The networks and hosts of one window.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    pub networks: BTreeMap<IpNet, Network>,
    pub hosts: BTreeMap<IpAddr, Host>,
}

/// A page as a file holds it. `rsined` has no default, so other JSON
/// does not pass for an empty page.
#[derive(Serialize, Deserialize)]
struct File<P> {
    rsined: u32,
    page: P,
}

/// Why a file is not a page.
#[derive(Debug)]
pub enum PageError {
    Syntax(serde_json::Error),
    /// Written by a later version, in this format.
    Newer(u32),
}

impl fmt::Display for PageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PageError::Syntax(e) => write!(f, "not a rsined page: {e}"),
            PageError::Newer(n) => write!(f, "written by a newer rsined (format {n})"),
        }
    }
}

impl std::error::Error for PageError {}

impl Page {
    /// Reads what [`Page::to_json`] wrote.
    pub fn parse(json: &[u8]) -> Result<Page, PageError> {
        let file: File<Page> = serde_json::from_slice(json).map_err(PageError::Syntax)?;
        if file.rsined > FORMAT {
            return Err(PageError::Newer(file.rsined));
        }
        Ok(file.page)
    }

    /// The page as a file holds it, readable and stable enough to diff.
    pub fn to_json(&self) -> String {
        let file = File {
            rsined: FORMAT,
            page: self,
        };
        let mut json = serde_json::to_string_pretty(&file).expect("string keys, no failing types");
        json.push('\n');
        json
    }

    pub fn is_empty(&self) -> bool {
        self.networks.is_empty() && self.hosts.is_empty()
    }

    /// Every network and host.
    pub fn nodes(&self) -> impl Iterator<Item = Node> {
        let networks = self.networks.keys().copied().map(Node::Network);
        networks.chain(self.hosts.keys().copied().map(Node::Host))
    }

    /// The narrowest network on the page `addr` belongs to.
    pub fn home(&self, addr: IpAddr) -> Option<IpNet> {
        self.networks
            .keys()
            .filter(|net| net.contains(&addr))
            .max_by_key(|net| net.prefix_len())
            .copied()
    }

    /// Whether some route leads over `addr`.
    pub fn routes(&self, addr: IpAddr) -> bool {
        self.hosts
            .iter()
            .any(|(target, host)| *target != addr && host.route.iter().any(|hop| hop.addr == addr))
    }

    /// Takes in what a scan found out about a host, and the routers on
    /// the way to it. Hosts that do not answer only count if they are
    /// already on the page.
    pub fn found(&mut self, found: Found) {
        let Found {
            addr,
            state,
            host,
            covered,
        } = found;
        match state.as_str() {
            "up" => {
                self.add_routers(addr, &host.route);
                self.hosts.entry(addr).or_default().take_in(host, &covered);
            }
            "down" => {
                if let Some(known) = self.hosts.get_mut(&addr) {
                    known.up = false;
                }
            }
            _ => {}
        }
    }

    fn add_routers(&mut self, target: IpAddr, route: &[Hop]) {
        for hop in route.iter().filter(|hop| hop.addr != target) {
            self.hosts.entry(hop.addr).or_insert_with(|| Host {
                up: true,
                names: hop.name.iter().cloned().collect(),
                ..Host::default()
            });
        }
    }

    /// Notes a finished scan of `targets` on the networks among them and
    /// on the hosts it saw.
    pub fn finished(&mut self, targets: &[Node], seen: &BTreeSet<IpAddr>, scan: &Past) {
        for (net, network) in &mut self.networks {
            if targets.contains(&Node::Network(*net)) {
                note(&mut network.scans, scan);
            }
        }
        for (addr, host) in &mut self.hosts {
            if seen.contains(addr) {
                note(&mut host.scans, scan);
            }
        }
    }

    /// Marks hosts down that a scan of `targets` should have seen: nmap
    /// does not mention hosts that do not answer.
    pub fn missed(&mut self, targets: &[Node], seen: &BTreeSet<IpAddr>) {
        for (addr, host) in &mut self.hosts {
            if !seen.contains(addr) && targets.iter().any(|t| covers(t, addr)) {
                host.up = false;
            }
        }
    }

    pub fn remove(&mut self, node: &Node) {
        match node {
            Node::Network(net) => drop(self.networks.remove(net)),
            Node::Host(addr) => drop(self.hosts.remove(addr)),
        }
    }

    /// The user's name for `node`.
    pub fn label(&self, node: &Node) -> Option<&str> {
        match node {
            Node::Network(net) => self.networks.get(net)?.label.as_deref(),
            Node::Host(addr) => self.hosts.get(addr)?.label.as_deref(),
        }
    }

    /// Names `node`; an empty name takes it away again.
    pub fn set_label(&mut self, node: &Node, label: &str) {
        let label = Some(label.trim()).filter(|l| !l.is_empty()).map(Into::into);
        match node {
            Node::Network(net) => {
                if let Some(network) = self.networks.get_mut(net) {
                    network.label = label;
                }
            }
            Node::Host(addr) => {
                if let Some(host) = self.hosts.get_mut(addr) {
                    host.label = label;
                }
            }
        }
    }

    /// Puts `node` at `at`, or leaves its place to the map again.
    pub fn place(&mut self, node: &Node, at: Option<Point>) {
        match node {
            Node::Network(net) => {
                if let Some(network) = self.networks.get_mut(net) {
                    network.at = at;
                }
            }
            Node::Host(addr) => {
                if let Some(host) = self.hosts.get_mut(addr) {
                    host.at = at;
                }
            }
        }
    }
}

/// Whether a scan of `target` includes `addr`.
fn covers(target: &Node, addr: &IpAddr) -> bool {
    match target {
        Node::Network(net) => net.contains(addr),
        Node::Host(host) => host == addr,
    }
}

/// Adds `scan`, in place of an earlier one with the same options.
fn note(scans: &mut Vec<Past>, scan: &Past) {
    scans.retain(|past| past.options != scan.options);
    scans.push(scan.clone());
}

impl Host {
    /// What to call the host: the user's name for it, else its first
    /// DNS name.
    pub fn name(&self) -> Option<&str> {
        self.label
            .as_deref()
            .or_else(|| self.names.first().map(String::as_str))
    }

    pub fn open_ports(&self) -> impl Iterator<Item = &Port> {
        self.ports.iter().filter(|p| p.state == "open")
    }

    /// Takes in a newer report. What the report says nothing about
    /// stays, so a ping sweep does not wipe the services found before.
    fn take_in(&mut self, new: Host, covered: &Coverage) {
        self.up = true;
        self.mac = new.mac.or(self.mac.take());
        self.device = new.device.or(self.device.take());
        replace_unless_empty(&mut self.names, new.names);
        replace_unless_empty(&mut self.os, new.os);
        replace_unless_empty(&mut self.route, new.route);
        update_scripts(&mut self.scripts, new.scripts);
        self.take_in_ports(new.ports, covered);
    }

    fn take_in_ports(&mut self, new: Vec<Port>, covered: &Coverage) {
        let old = std::mem::take(&mut self.ports);
        let (looked_at, mut ports): (Vec<_>, Vec<_>) =
            old.into_iter().partition(|p| p.is_covered(covered));
        for mut port in new {
            if let Some(old) = looked_at.iter().find(|p| p.id() == port.id()) {
                port.keep_details_of(old);
            }
            ports.push(port);
        }
        ports.sort_by(|a, b| a.id().cmp(&b.id()));
        self.ports = ports;
    }
}

impl Port {
    fn id(&self) -> (u16, &str) {
        (self.number, &self.protocol)
    }

    fn is_covered(&self, covered: &Coverage) -> bool {
        covered
            .iter()
            .any(|(protocol, range)| *protocol == self.protocol && range.contains(&self.number))
    }

    /// A quick scan names the service from a table; what an earlier,
    /// closer look at the same service found out stays.
    fn keep_details_of(&mut self, old: &Port) {
        if self.version.is_empty() && self.state == old.state {
            self.service.clone_from(&old.service);
            self.version.clone_from(&old.version);
        }
        let new = std::mem::replace(&mut self.scripts, old.scripts.clone());
        update_scripts(&mut self.scripts, new);
    }
}

fn replace_unless_empty<T>(old: &mut Vec<T>, new: Vec<T>) {
    if !new.is_empty() {
        *old = new;
    }
}

/// Newer output of a script replaces older.
fn update_scripts(scripts: &mut Vec<Script>, new: Vec<Script>) {
    scripts.retain(|old| new.iter().all(|n| n.id != old.id));
    scripts.extend(new);
}

#[cfg(test)]
mod tests;
