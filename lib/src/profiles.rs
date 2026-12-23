//! The scans file: which scans the menus and buttons offer, and how
//! nmap is run.

use std::fmt;

use crate::page::Node;

/// The user's scans and the command that runs them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profiles {
    /// nmap and options it always gets, e.g. `ssh`, `taz`, `nmap`.
    pub command: Vec<String>,
    pub scans: Vec<Profile>,
}

/// One scan on offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub options: String,
    pub scope: Scope,
}

/// What a scan is offered for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Network,
    Host,
    Any,
}

/// A line that is none, with its 1-based number.
#[derive(Debug, PartialEq, Eq)]
pub struct ProfilesError {
    pub line: usize,
    pub msg: String,
}

impl fmt::Display for ProfilesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "scans line {}: {}", self.line, self.msg)
    }
}

impl std::error::Error for ProfilesError {}

enum Line {
    Command(Vec<String>),
    Scan(Profile),
}

impl Profiles {
    pub fn parse(source: &str) -> Result<Profiles, ProfilesError> {
        let mut profiles = Profiles {
            command: vec!["nmap".into()],
            scans: Vec::new(),
        };
        for (i, line) in source.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('|') {
                continue;
            }
            match parse_line(line).map_err(|msg| ProfilesError { line: i + 1, msg })? {
                Line::Command(command) => profiles.command = command,
                Line::Scan(scan) => profiles.scans.push(scan),
            }
        }
        Ok(profiles)
    }

    /// The scans that suit all of `nodes`; every one if there are none.
    pub fn suiting(&self, nodes: &[Node]) -> Vec<&Profile> {
        self.scans
            .iter()
            .filter(|scan| nodes.iter().all(|node| scan.scope.suits(node)))
            .collect()
    }

    pub fn named(&self, name: &str) -> Option<&Profile> {
        self.scans.iter().find(|scan| scan.name == name)
    }
}

impl Scope {
    fn suits(self, node: &Node) -> bool {
        match self {
            Scope::Any => true,
            Scope::Network => matches!(node, Node::Network(_)),
            Scope::Host => matches!(node, Node::Host(_)),
        }
    }
}

fn parse_line(line: &str) -> Result<Line, String> {
    let (keyword, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let scope = match keyword {
        "command" => return parse_command(rest).map(Line::Command),
        "network" => Scope::Network,
        "host" => Scope::Host,
        "any" => Scope::Any,
        other => return Err(format!("{other:?} is not command, network, host or any")),
    };
    let (name, options) = rest
        .trim()
        .strip_prefix('"')
        .and_then(|rest| rest.split_once('"'))
        .ok_or("the name belongs in quotes")?;
    options_of(options)?;
    Ok(Line::Scan(Profile {
        name: name.into(),
        options: options.trim().into(),
        scope,
    }))
}

fn parse_command(text: &str) -> Result<Vec<String>, String> {
    let words = options_of(text)?;
    if words.is_empty() {
        return Err("command needs a program".into());
    }
    Ok(words)
}

/// `text` in words as a shell splits it.
pub fn options_of(text: &str) -> Result<Vec<String>, String> {
    shlex::split(text).ok_or_else(|| format!("unfinished quotes in {text:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUNDLED: &str = include_str!("../assets/scans");

    const NET: Node = Node::Network(ipnet::IpNet::V4(ipnet::Ipv4Net::new_assert(
        std::net::Ipv4Addr::new(10, 0, 0, 0),
        24,
    )));
    const HOST: Node = Node::Host(std::net::IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 1)));

    #[test]
    fn a_scans_file() {
        let source = "\
| comment
command ssh taz nmap

network \"Ping sweep\"  -sn
host    \"SNMP\"        -sU --script \"snmp-info,snmp-sysdescr\"
";
        let profiles = Profiles::parse(source).expect("valid");
        assert_eq!(profiles.command, ["ssh", "taz", "nmap"]);
        let snmp = profiles.named("SNMP").expect("listed");
        assert_eq!(
            options_of(&snmp.options).expect("quoted right"),
            ["-sU", "--script", "snmp-info,snmp-sysdescr"]
        );
    }

    #[test]
    fn mistakes_name_their_line() {
        let cases = [
            ("network Ping -sn", 1, "quotes"),
            ("\nsweep \"Ping\" -sn", 2, "not command, network"),
            ("host \"A\" --script \"vuln", 1, "unfinished"),
            ("command", 1, "program"),
        ];
        for (source, line, msg) in cases {
            let e = Profiles::parse(source).expect_err(source);
            assert_eq!(e.line, line, "{source}");
            assert!(e.msg.contains(msg), "{source}: {e}");
        }
    }

    #[test]
    fn scans_suit_what_is_selected() {
        let profiles = Profiles::parse(BUNDLED).expect("bundled scans are valid");
        let cases: [(&[Node], &str, &str); 3] = [
            (&[NET], "Ping sweep", "All TCP ports"),
            (&[HOST], "Services", "Ping sweep"),
            (&[NET, HOST], "Services", "SNMP"),
        ];
        for (nodes, first, missing) in cases {
            let suiting = profiles.suiting(nodes);
            assert_eq!(suiting[0].name, first, "{nodes:?}");
            assert!(suiting.iter().all(|s| s.name != missing), "{nodes:?}");
        }
    }
}
