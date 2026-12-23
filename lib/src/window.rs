//! A window of nined: the page as a map, details of what is selected
//! beside it, a status line, the window menu and keys running commands.

mod commands;
mod draw;
mod files;
mod pointer;
mod scanning;

use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;

use wimp::canvas::{Canvas, Rect};
use wimp::dialog::Dialog;
use wimp::filepicker::FilePicker;
use wimp::furniture::Layout;
use wimp::input::Input;
use wimp::keymap::{Key, Stroke};
use wimp::popups::{MenuContext, MenuEvent, Popups};
use wimp::snapshot::Document;
use wimp::store;

use crate::config::Config;
use crate::form::{Form, FormEvent};
use crate::map::Map;
use crate::page::{Node, Page};
use crate::scan::Scan;
pub use commands::COMMANDS;
use files::{Closing, Purpose};
use pointer::Drag;

/// What the windows have to do after an input was handled.
pub type Action = wimp::app::Action<Window>;

/// One window.
pub struct Window {
    config: Rc<Config>,
    page: Page,
    /// `page` laid out; see [`Window::changed`].
    map: Map,
    selection: BTreeSet<Node>,
    path: Option<PathBuf>,
    modified: bool,
    scans: Vec<Scan>,
    /// The page position at the top left of the view.
    scroll: (i32, i32),
    details: bool,
    /// The first line of the details shown.
    details_top: usize,
    pointer: (i32, i32),
    shift: bool,
    drag: Option<Drag>,
    overlay: Option<Overlay>,
    furniture: Layout,
    popups: Popups,
    message: Option<String>,
    focused: bool,
}

/// What is open over the window and takes its input.
enum Overlay {
    Form(Form, Question),
    Picker(FilePicker, Purpose),
    Closing(Dialog<Closing>),
}

/// What a form is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Question {
    Scan,
    Label(Node),
}

impl Window {
    pub fn new(config: Rc<Config>) -> Window {
        Window {
            config,
            page: Page::default(),
            map: Map::default(),
            selection: BTreeSet::new(),
            path: None,
            modified: false,
            scans: Vec::new(),
            scroll: (0, 0),
            details: true,
            details_top: 0,
            pointer: (0, 0),
            shift: false,
            drag: None,
            overlay: None,
            furniture: Layout { w: 960, h: 640 },
            popups: Popups::default(),
            message: None,
            focused: true,
        }
    }

    /// A window on the page in the file at `path`.
    pub fn open(path: PathBuf, config: Rc<Config>) -> io::Result<Window> {
        let page = Page::parse(&store::read(&path)?)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        Ok(Window {
            path: Some(path),
            ..Window::showing(page, config)
        })
    }

    /// The window as [`wimp::app::View::snapshot`] kept it.
    pub fn restore(bytes: &[u8], config: Rc<Config>) -> Option<Window> {
        let kept = Document::parse(bytes)?;
        let page = Page::parse(&kept.bytes).ok()?;
        Some(Window {
            path: kept.path,
            modified: kept.modified,
            ..Window::showing(page, config)
        })
    }

    fn showing(page: Page, config: Rc<Config>) -> Window {
        Window {
            map: Map::of(&page),
            page,
            ..Window::new(config)
        }
    }

    /// Still as it opened: a page opened from here takes its place.
    fn untouched(&self) -> bool {
        self.path.is_none() && !self.modified && self.page.is_empty()
    }

    pub fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .map_or("<Untitled>".into(), |p| p.display().to_string());
        let mark = if self.modified { " *" } else { "" };
        format!("{name}{mark}")
    }

    /// Help text: keys and every command.
    pub fn help_text(config: &Config) -> String {
        commands::help(config)
    }

    /// The page changed: lay it out again.
    fn changed(&mut self) -> Action {
        self.modified = true;
        self.lay_out()
    }

    fn lay_out(&mut self) -> Action {
        self.map = Map::of(&self.page);
        let nodes: BTreeSet<Node> = self.page.nodes().collect();
        self.selection.retain(|node| nodes.contains(node));
        self.scroll_by(0, 0)
    }

    /// Handles one input event: whatever is open over the window comes
    /// first, then the menus, then the window itself.
    pub fn handle(&mut self, input: Input) -> Action {
        match input {
            Input::Resize { w, h } => {
                self.furniture = Layout { w, h };
                return self.scroll_by(0, 0);
            }
            Input::Focus(focused) => {
                self.focused = focused;
                return Action::Redraw;
            }
            Input::Motion { x, y } => self.pointer = (x, y),
            Input::Key(_) | Input::Char(_) | Input::Press { .. } => self.message = None,
            _ => {}
        }
        match self.overlay.take() {
            Some(overlay) => self.answer(overlay, input),
            None => self.input(input),
        }
    }

    fn input(&mut self, input: Input) -> Action {
        match input {
            Input::CloseRequest => self.close(),
            Input::Press { x, y, button } => self.press(x, y, button),
            Input::Repeat { x, y, count: 2 } => self.double_click(x, y),
            Input::Release { .. } => self.release(),
            Input::Motion { x, y } => self.motion(x, y),
            Input::Wheel(lines) => self.wheel(lines),
            Input::Key(stroke) => self.key(stroke),
            _ => Action::None,
        }
    }

    /// Passes `input` to `overlay`, which stays open unless it is done.
    fn answer(&mut self, overlay: Overlay, input: Input) -> Action {
        match overlay {
            Overlay::Form(form, question) => self.fill_in(form, question, input),
            Overlay::Picker(picker, purpose) => self.pick(picker, purpose, input),
            Overlay::Closing(dialog) => self.answer_closing(dialog, input),
        }
    }

    fn fill_in(&mut self, mut form: Form, question: Question, input: Input) -> Action {
        let event = form.handle(input, self.bounds(), &self.config.font);
        let answers = match event {
            FormEvent::Cancelled => return Action::Redraw,
            FormEvent::None => {
                self.overlay = Some(Overlay::Form(form, question));
                return Action::None;
            }
            FormEvent::Redraw => {
                self.overlay = Some(Overlay::Form(form, question));
                return Action::Redraw;
            }
            FormEvent::Done(answers) => answers,
        };
        let result = match (question, answers.as_slice()) {
            (Question::Scan, [targets, options]) => self.order(targets, options),
            (Question::Label(node), [label]) => {
                self.page.set_label(&node, label);
                Ok(self.changed())
            }
            _ => Ok(Action::Redraw),
        };
        result.unwrap_or_else(|mistake| {
            self.overlay = Some(Overlay::Form(form, question));
            self.say(mistake)
        })
    }

    fn ask(&mut self, form: Form, question: Question) -> Action {
        self.popups.close();
        self.overlay = Some(Overlay::Form(form, question));
        Action::Redraw
    }

    fn key(&mut self, stroke: Stroke) -> Action {
        if self.popups.is_open() && stroke == Stroke::plain(Key::Escape) {
            self.popups.close();
            return Action::Redraw;
        }
        let config = Rc::clone(&self.config);
        match config.keys.get(&stroke) {
            Some(calls) => self.run(calls),
            None => Action::None,
        }
    }

    /// Runs the popups with a menu context, then acts on what they report.
    fn with_menus(&mut self, act: impl FnOnce(&mut Popups, &MenuContext) -> MenuEvent) -> Action {
        let mut popups = std::mem::take(&mut self.popups);
        let config = Rc::clone(&self.config);
        let event = act(&mut popups, &self.menu_context(&config));
        let action = match event {
            MenuEvent::None => Action::None,
            MenuEvent::Redraw => Action::Redraw,
            MenuEvent::Run { calls, keep_open } => {
                let action = Action::Redraw.and(self.run(&calls));
                if keep_open {
                    popups.refresh(&self.menu_context(&config));
                }
                action
            }
        };
        self.popups = popups;
        action
    }

    fn menu_context<'a>(&'a self, config: &'a Config) -> MenuContext<'a> {
        MenuContext {
            menus: &config.menus,
            host: self,
            font: &config.font,
            bounds: self.bounds(),
        }
    }

    fn say(&mut self, msg: impl Into<String>) -> Action {
        self.message = Some(msg.into());
        Action::Redraw
    }

    fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.furniture.w, self.furniture.h)
    }
}

/// nined as one of the windows [`wimp::frontend::run`] shows.
impl wimp::app::View for Window {
    fn handle(&mut self, input: Input) -> Action {
        Window::handle(self, input)
    }

    fn draw(&self, canvas: &mut Canvas) {
        Window::draw(self, canvas);
    }

    fn title(&self) -> String {
        Window::title(self)
    }

    fn report(&mut self, message: String) {
        self.say(message);
    }

    fn modifiers(&mut self, shift: bool, _ctrl: bool) -> Action {
        self.shift = shift;
        Action::None
    }

    fn woken(&mut self) -> Action {
        self.take_in_scans()
    }

    fn new_window(&mut self) -> Option<Window> {
        Some(Window::new(Rc::clone(&self.config)))
    }

    fn snapshot(&self) -> Option<Vec<u8>> {
        let kept = Document {
            path: self.path.clone(),
            modified: self.modified,
            bytes: self.page.to_json().into_bytes(),
        };
        Some(kept.to_bytes())
    }

    /// Another browser's window of a shared session: its page here.
    fn absorb(&mut self, snapshot: &[u8]) -> bool {
        let Some(page) = Document::parse(snapshot).and_then(|d| Page::parse(&d.bytes).ok()) else {
            return false;
        };
        if page != self.page {
            self.page = page;
            self.changed();
        }
        true
    }
}

#[cfg(test)]
mod tests;
