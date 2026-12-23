//! Commands, named as in keys and menus files: help text for menus and
//! `--help`, and a handler.

use std::fmt::Write;

use wimp::command::Call;
use wimp::popups::MenuHost;

use super::{Action, Window};
use crate::config::Config;

type Handler = fn(&mut Window, &Call) -> Action;

/// A command: name, help text and handler.
pub struct Command {
    pub name: &'static str,
    pub help: &'static str,
    run: Handler,
}

/// Every command nined knows.
pub static COMMANDS: &[Command] = &[
    Command {
        name: "COUNT",
        help: "Count one up",
        run: |w, _| {
            w.count += 1;
            Action::Redraw
        },
    },
    Command {
        name: "NEWWINDOW",
        help: "Open another window",
        run: |w, _| Action::Open(Box::new(Window::new(std::rc::Rc::clone(&w.config)))),
    },
    Command {
        name: "CLOSEWINDOW",
        help: "Close this window",
        run: |_, _| Action::Close,
    },
];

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
}

impl MenuHost for Window {
    fn known(&self, calls: &[Call]) -> bool {
        calls.iter().all(|c| find(&c.name).is_some())
    }

    fn ticked(&self, _calls: &[Call]) -> bool {
        false
    }

    fn shortcut(&self, calls: &[Call]) -> Option<String> {
        self.config.keys.key_for(calls).map(|s| s.label())
    }

    fn help(&self, calls: &[Call]) -> Option<String> {
        calls
            .first()
            .and_then(|c| find(&c.name))
            .map(|c| c.help.to_owned())
    }
}

/// The help text for `config`: keys and commands.
pub fn help(config: &Config) -> String {
    let mut out = String::from("Keys:\n");
    for (stroke, calls) in config.keys.bindings() {
        let calls = wimp::command::render(calls);
        writeln!(out, "  {:<10} {calls}", stroke.to_string()).expect("writing to a String");
    }
    out.push_str("\nCommands (keys and menus files in ~/.config/nined):\n");
    for c in COMMANDS {
        writeln!(out, "  {:<15} {}", c.name, c.help).expect("writing to a String");
    }
    out
}
