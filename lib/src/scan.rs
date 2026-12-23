//! A running nmap: started here, read on a thread of its own, stopped
//! when dropped.

use std::collections::BTreeSet;
use std::io::{self, BufReader, Read};
use std::net::IpAddr;
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use ipnet::IpNet;

use crate::nmap::{self, Event};
use crate::page::Node;
use crate::profiles::options_of;

/// How often nmap says how far it is.
const PROGRESS: [&str; 2] = ["--stats-every", "1s"];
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
    messages: Receiver<Message>,
    child: Arc<Mutex<Child>>,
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
        let mut arguments: Vec<String> = ["-oX", "-"].map(Into::into).into();
        arguments.extend(PROGRESS.map(Into::into));
        arguments.extend(options_of(&self.options)?);
        if self.targets.iter().any(|t| t.contains(':')) && !arguments.iter().any(|a| a == "-6") {
            arguments.push("-6".into());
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
    /// Runs `command` (nmap, or what leads to it) for `order`. `wake` is
    /// called from another thread whenever [`Scan::messages`] has more.
    pub fn start(command: &[String], order: Order, wake: fn()) -> Result<Scan, String> {
        let (program, leading) = command.split_first().ok_or("no command for nmap")?;
        let mut child = Command::new(program)
            .args(leading)
            .args(order.arguments()?)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{program}: {e}"))?;
        let stdout = child.stdout.take().ok_or("nmap has no output")?;
        let stderr = child.stderr.take().ok_or("nmap has no error output")?;
        let child = Arc::new(Mutex::new(child));
        let (sender, messages) = mpsc::channel();
        let reader = Reader {
            child: Arc::clone(&child),
            sender,
            wake,
        };
        thread::spawn(move || reader.run(stdout, stderr));
        Ok(Scan {
            order,
            progress: "running".into(),
            seen: BTreeSet::new(),
            messages,
            child,
        })
    }

    /// What arrived since the last call.
    pub fn messages(&self) -> Vec<Message> {
        self.messages.try_iter().collect()
    }

    /// Whether `node` is among the targets.
    pub fn is_on(&self, node: &Node) -> bool {
        self.order.nodes().contains(node)
    }
}

/// Closing the window or stopping the scan ends nmap; one that has
/// ended already is no problem.
impl Drop for Scan {
    fn drop(&mut self) {
        let _ = lock(&self.child).kill();
    }
}

fn lock(child: &Mutex<Child>) -> MutexGuard<'_, Child> {
    child.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The thread that reads nmap's output.
struct Reader {
    child: Arc<Mutex<Child>>,
    sender: Sender<Message>,
    wake: fn(),
}

impl Reader {
    fn run(self, stdout: ChildStdout, stderr: ChildStderr) {
        let complaints = thread::spawn(move || read_all(stderr));
        let mut finished = false;
        let read = nmap::read(BufReader::new(stdout), |event| {
            finished |= matches!(event, Event::Finished { .. });
            self.send(Message::Event(event));
        });
        let complaints = complaints.join().unwrap_or_default();
        let status = lock(&self.child).wait();
        self.send(Message::Ended(outcome(finished, read, &complaints, status)));
    }

    /// The window may be gone, and with it the interest in the scan.
    fn send(&self, message: Message) {
        if self.sender.send(message).is_ok() {
            (self.wake)();
        }
    }
}

fn read_all(mut from: impl Read) -> String {
    let mut bytes = Vec::new();
    match from.read_to_end(&mut bytes) {
        Ok(_) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) => e.to_string(),
    }
}

/// Whether nmap ran to its end; if not, the best account of why, its
/// own before the consequences.
fn outcome(
    finished: bool,
    read: Result<(), String>,
    complaints: &str,
    status: io::Result<std::process::ExitStatus>,
) -> Result<(), String> {
    if finished && read.is_ok() {
        return Ok(());
    }
    let complaints: Vec<&str> = complaints
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && *line != "QUITTING!")
        .collect();
    if !complaints.is_empty() {
        return Err(complaints.join(" "));
    }
    read?;
    Err(match status {
        Ok(status) => format!("nmap ended early ({status})"),
        Err(e) => e.to_string(),
    })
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
