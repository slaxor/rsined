//! Commands, named as in keys and menus files: help text for menus and
//! `--help`, and a handler.

use std::fmt::Write;

use wimp::command::Call;
use wimp::menus::{Entry, MenuDef};
use wimp::popups::MenuHost;

use super::{Action, Question, Window};
use crate::config::Config;
use crate::form::Form;
use crate::page::Node;
use crate::profiles::Profile;

/// The menu of the scans for what is selected, by its name in the menus
/// file.
const SCANS_MENU: &str = "SCANS";

type Handler = fn(&mut Window, &Call) -> Action;

/// A command: name, help text and handler.
pub struct Command {
    pub name: &'static str,
    pub help: &'static str,
    run: Handler,
}

/// Every command rsined knows.
pub static COMMANDS: &[Command] = &[
    Command {
        name: "DISCOVER",
        help: "Look for hosts, in this machine's networks to begin with",
        run: |w, _| w.ask_discover(),
    },
    Command {
        name: "SCAN",
        help: "Scan what is selected: with the named scan, or ask how",
        run: |w, call| match call.str() {
            Some(name) => w.scan_with(name),
            None => w.ask_scan(),
        },
    },
    Command {
        name: "STOP",
        help: "Stop the running scans, keeping what they found",
        run: |w, _| w.stop(),
    },
    Command {
        name: "LABEL",
        help: "Give what is selected a name of your own",
        run: |w, _| w.ask_label(),
    },
    Command {
        name: "DELETE",
        help: "Take what is selected off the page",
        run: |w, _| w.delete(),
    },
    Command {
        name: "SELECTALL",
        help: "Select every network and host",
        run: |w, _| {
            w.selection = w.page.nodes().collect();
            Action::Redraw
        },
    },
    Command {
        name: "ARRANGE",
        help: "Undo moves: of what is selected, or of everything",
        run: |w, _| w.arrange(),
    },
    Command {
        name: "DETAILS",
        help: "Show or hide the details pane",
        run: |w, _| {
            w.details = !w.details;
            w.scroll_by(0, 0)
        },
    },
    Command {
        name: "OPEN",
        help: "Open a page from a file",
        run: |w, _| w.ask_open(),
    },
    Command {
        name: "SAVE",
        help: "Save the page to its file",
        run: |w, _| w.save(super::Purpose::Save),
    },
    Command {
        name: "SAVEAS",
        help: "Save the page under a new name",
        run: |w, _| w.save_as(super::Purpose::Save),
    },
    Command {
        name: "SCROLLX",
        help: "Scroll sideways by a number of pixels",
        run: |w, call| w.scroll_by(pixels(call), 0),
    },
    Command {
        name: "SCROLLY",
        help: "Scroll down by a number of pixels",
        run: |w, call| w.scroll_by(0, pixels(call)),
    },
    Command {
        name: "NEWWINDOW",
        help: "Open another window",
        run: |w, _| Action::Open(Box::new(Window::new(std::rc::Rc::clone(&w.config)))),
    },
    Command {
        name: "CLOSEWINDOW",
        help: "Close this window, asking if changes would be lost",
        run: |w, _| w.close(),
    },
];

fn pixels(call: &Call) -> i32 {
    call.int().and_then(|n| i32::try_from(n).ok()).unwrap_or(0)
}

pub(super) fn find(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.name == name)
}

impl Window {
    /// Runs `calls` in order.
    pub fn run(&mut self, calls: &[Call]) -> Action {
        calls.iter().fold(Action::None, |action, call| {
            let next = match find(&call.name) {
                Some(c) => (c.run)(self, call),
                None => self.say(format!("Unknown command {}", call.name)),
            };
            action.and(next)
        })
    }

    fn ask_label(&mut self) -> Action {
        let Some(node) = self.selection.first().copied() else {
            return self.say("Select a host or network to label");
        };
        let label = self.page.label(&node).unwrap_or_default();
        let form = Form::new(&format!("Label {node}"), "Set").field("Label", label);
        self.ask(form, Question::Label(node))
    }

    fn delete(&mut self) -> Action {
        if self.selection.is_empty() {
            return self.say("Select what to delete");
        }
        for node in std::mem::take(&mut self.selection) {
            self.page.remove(&node);
        }
        self.changed()
    }

    fn arrange(&mut self) -> Action {
        let nodes: Vec<Node> = if self.selection.is_empty() {
            self.page.nodes().collect()
        } else {
            self.selection.iter().copied().collect()
        };
        for node in nodes {
            self.page.place(&node, None);
        }
        self.changed()
    }

    /// The scans on offer for what is selected.
    pub(super) fn offered(&self) -> Vec<&Profile> {
        let nodes: Vec<Node> = self.selection.iter().copied().collect();
        self.config.profiles.suiting(&nodes)
    }
}

impl MenuHost for Window {
    fn known(&self, calls: &[Call]) -> bool {
        calls.iter().all(|c| find(&c.name).is_some())
    }

    fn ticked(&self, calls: &[Call]) -> bool {
        self.details && calls == [Call::new("DETAILS")]
    }

    fn shortcut(&self, calls: &[Call]) -> Option<String> {
        self.config.keys.key_for(calls).map(|s| s.label())
    }

    fn help(&self, calls: &[Call]) -> Option<String> {
        let call = calls.first()?;
        if let Some(profile) = call.str().and_then(|name| self.config.profiles.named(name)) {
            return Some(format!("nmap {}", profile.options));
        }
        find(&call.name).map(|c| c.help.to_owned())
    }

    fn dynamic(&self, name: &str) -> Option<MenuDef> {
        (name == SCANS_MENU).then(|| MenuDef {
            title: "Scan".into(),
            entries: self
                .offered()
                .into_iter()
                .map(|profile| Entry {
                    label: profile.name.clone(),
                    command: Some(vec![Call::new("SCAN").with(profile.name.as_str())]),
                    submenu: None,
                    separator_after: false,
                })
                .collect(),
        })
    }
}

/// The help text for `config`: keys and commands.
pub fn help(config: &Config) -> String {
    let mut out = String::from("Keys:\n");
    for (stroke, calls) in config.keys.bindings() {
        let calls = wimp::command::render(calls);
        writeln!(out, "  {:<10} {calls}", stroke.to_string()).expect("writing to a String");
    }
    out.push_str("\nCommands (keys and menus files in ~/.config/rsined):\n");
    for c in COMMANDS {
        writeln!(out, "  {:<15} {}", c.name, c.help).expect("writing to a String");
    }
    out.push_str("\nScans (scans file in ~/.config/rsined):\n");
    for scan in &config.profiles.scans {
        writeln!(out, "  {:<18} {}", scan.name, scan.options).expect("writing to a String");
    }
    out
}
