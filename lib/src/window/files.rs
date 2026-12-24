//! Opening and saving pages, and closing a window without losing one.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use wimp::dialog::{Dialog, DialogEvent};
use wimp::filepicker::{FilePicker, PickEvent, PickMode};
use wimp::filetype::Kind;
use wimp::input::Input;
use wimp::store;

use super::{Action, Overlay, Window};

/// NetMap, the filetype of pages.
pub const FILETYPE: u16 = 0xa9e;

const UNTITLED: &str = "network";

/// What the file picker is open for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Purpose {
    Open,
    Save,
    SaveAndClose,
}

/// The answers of the box that asks before closing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Closing {
    Discard,
    Cancel,
    Save,
}

impl Window {
    pub(super) fn ask_open(&mut self) -> Action {
        let picker = FilePicker::open(self.path.as_deref()).only(&[Kind::Type(FILETYPE)]);
        self.show_picker(picker, Purpose::Open)
    }

    pub(super) fn save_as(&mut self, purpose: Purpose) -> Action {
        let picker = match &self.path {
            Some(path) => FilePicker::save(Some(path)),
            None => {
                let dir = store::current_dir().or_else(store::home);
                let dir = dir.as_deref().unwrap_or(Path::new("/"));
                FilePicker::new(PickMode::Save, dir, "")
            }
        }
        .typed(FILETYPE, UNTITLED);
        self.show_picker(picker, purpose)
    }

    fn show_picker(&mut self, picker: FilePicker, purpose: Purpose) -> Action {
        self.overlay = Some(Overlay::Picker(picker, purpose));
        Action::Redraw
    }

    pub(super) fn save(&mut self, purpose: Purpose) -> Action {
        let Some(path) = self.path.clone() else {
            return self.save_as(purpose);
        };
        if let Err(e) = store::write(&path, self.page.to_json()) {
            return self.say(format!("{}: {e}", path.display()));
        }
        self.modified = false;
        match purpose {
            Purpose::SaveAndClose => Action::Close,
            _ => self.say(format!("Saved {}", path.display())),
        }
    }

    pub(super) fn pick(
        &mut self,
        mut picker: FilePicker,
        purpose: Purpose,
        input: Input,
    ) -> Action {
        let action = match picker.handle(input, self.bounds(), &self.config.font) {
            PickEvent::Cancelled => return Action::Redraw,
            PickEvent::Chosen(path) => return Action::Redraw.and(self.picked(path, purpose)),
            PickEvent::None => Action::None,
            PickEvent::Redraw => Action::Redraw,
        };
        self.overlay = Some(Overlay::Picker(picker, purpose));
        action
    }

    fn picked(&mut self, path: PathBuf, purpose: Purpose) -> Action {
        if purpose != Purpose::Open {
            self.path = Some(path);
            return self.save(purpose);
        }
        match Window::open(path.clone(), Rc::clone(&self.config)) {
            Ok(window) if self.untouched() => Action::Replace(Box::new(window)),
            Ok(window) => Action::Open(Box::new(window)),
            Err(e) => self.say(format!("{}: {e}", path.display())),
        }
    }

    pub(super) fn close(&mut self) -> Action {
        if !self.modified {
            return Action::Close;
        }
        self.overlay = Some(Overlay::Closing(
            Dialog::new(&self.title(), "Save the page before closing?")
                .button("Discard", Closing::Discard)
                .button("Cancel", Closing::Cancel)
                .cancel()
                .button("Save", Closing::Save)
                .default(),
        ));
        Action::Redraw
    }

    pub(super) fn answer_closing(&mut self, mut dialog: Dialog<Closing>, input: Input) -> Action {
        let action = match dialog.handle(input, self.bounds(), &self.config.font) {
            DialogEvent::Chosen(Closing::Discard) => return Action::Close,
            DialogEvent::Chosen(Closing::Cancel) => return Action::Redraw,
            DialogEvent::Chosen(Closing::Save) => return self.save(Purpose::SaveAndClose),
            DialogEvent::None => Action::None,
            DialogEvent::Redraw => Action::Redraw,
        };
        self.overlay = Some(Overlay::Closing(dialog));
        action
    }
}
