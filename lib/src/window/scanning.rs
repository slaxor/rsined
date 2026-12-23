//! Scans of a window: ordered from the selection or a form, and what
//! they find taken into the page while they run.

use super::{Action, Question, Window};
use crate::form::Form;
use crate::nmap::Event;
use crate::page::{Network, Node, Past};
use crate::scan::{Message, Order, Scan, own_networks};

impl Window {
    /// Asks for targets and options, with this machine's networks as
    /// targets to begin with.
    pub(super) fn ask_discover(&mut self) -> Action {
        let targets: Vec<String> = own_networks().iter().map(ToString::to_string).collect();
        self.selection.clear();
        self.ask_how(&targets.join(" "))
    }

    /// Asks for targets and options for what is selected.
    pub(super) fn ask_scan(&mut self) -> Action {
        if self.selection.is_empty() {
            return self.ask_discover();
        }
        self.ask_how(&self.selected_targets())
    }

    fn ask_how(&mut self, targets: &str) -> Action {
        let offered = self.offered();
        let first = offered.first().map_or("", |p| p.options.as_str());
        let form = Form::new("Scan", "Start")
            .field("Targets", targets)
            .field("Options", first);
        let form = offered
            .iter()
            .fold(form, |form, p| form.preset(&p.name, &p.options));
        self.ask(form, Question::Scan)
    }

    /// Runs the scan called `name` on what is selected.
    pub(super) fn scan_with(&mut self, name: &str) -> Action {
        if self.selection.is_empty() {
            return self.ask_discover();
        }
        let Some(profile) = self.config.profiles.named(name) else {
            return self.say(format!("No scan called {name:?}"));
        };
        let options = profile.options.clone();
        self.order(&self.selected_targets(), &options)
            .unwrap_or_else(|mistake| self.say(mistake))
    }

    fn selected_targets(&self) -> String {
        let targets: Vec<String> = self.selection.iter().map(ToString::to_string).collect();
        targets.join(" ")
    }

    /// Starts a scan; networks it is for appear on the page at once. An
    /// error is the user's to correct.
    pub(super) fn order(&mut self, targets: &str, options: &str) -> Result<Action, String> {
        let order = Order::new(targets, options)?;
        let nodes = order.nodes();
        let scan = Scan::start(&self.config.profiles.command, order, self.config.wake)?;
        self.scans.push(scan);
        let mut added = false;
        for node in nodes {
            if let Node::Network(net) = node
                && !self.page.networks.contains_key(&net)
            {
                self.page.networks.insert(net, Network::default());
                self.selection.insert(node);
                added = true;
            }
        }
        Ok(if added {
            self.changed()
        } else {
            Action::Redraw
        })
    }

    pub(super) fn stop(&mut self) -> Action {
        let stopped = std::mem::take(&mut self.scans).len();
        match stopped {
            0 => self.say("No scan is running"),
            1 => self.say("Stopped the scan"),
            n => self.say(format!("Stopped {n} scans")),
        }
    }

    /// Takes in what the scans sent since the last time. The last one to
    /// end sums up; before that the others' progress is of more interest.
    pub(super) fn take_in_scans(&mut self) -> Action {
        let mut action = Action::None;
        let mut summary = None;
        for mut scan in std::mem::take(&mut self.scans) {
            let mut running = true;
            for message in scan.messages() {
                running &= !matches!(message, Message::Ended(_));
                if matches!(message, Message::Ended(Ok(()))) {
                    summary = Some(scan.progress.clone());
                }
                action = action.and(self.take_in(&mut scan, message));
            }
            if running {
                self.scans.push(scan);
            }
        }
        match summary {
            Some(summary) if self.scans.is_empty() => action.and(self.say(summary)),
            _ => action,
        }
    }

    fn take_in(&mut self, scan: &mut Scan, message: Message) -> Action {
        match message {
            Message::Event(Event::Progress { task, percent }) => {
                scan.progress = format!("{task} {percent}%");
                Action::Redraw
            }
            Message::Event(Event::Found(found)) => {
                scan.seen.insert(found.addr);
                self.page.found(*found);
                self.changed()
            }
            Message::Event(Event::Finished { time, summary }) => {
                self.finish(scan, time);
                scan.progress = summary;
                self.changed()
            }
            Message::Ended(Ok(())) => Action::Redraw,
            Message::Ended(Err(e)) => self.say(format!("nmap: {e}")),
        }
    }

    fn finish(&mut self, scan: &Scan, time: String) {
        let targets = scan.order.nodes();
        let past = Past {
            options: scan.order.options.clone(),
            finished: time,
        };
        self.page.finished(&targets, &scan.seen, &past);
        if !scan.order.leaves_out_some() {
            self.page.missed(&targets, &scan.seen);
        }
    }

    /// The running scans for the status line.
    pub(super) fn progress(&self) -> Option<String> {
        let last = self.scans.last()?;
        let others = match self.scans.len() - 1 {
            0 => String::new(),
            n => format!(" (and {n} more)"),
        };
        Some(format!("{}: {}{others}", last.order, last.progress))
    }
}
