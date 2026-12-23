//! A window of nined: furniture, a work area, a status line,
//! the window menu and keys running commands. It counts, to show where
//! state, snapshots and commands go; replace that with the application.

mod commands;

use std::rc::Rc;

use wimp::canvas::{Canvas, Rect};
use wimp::furniture::{self, Extent, Furniture, Layout, Part};
use wimp::input::{Button, Input};
use wimp::keymap::{Key, Stroke};
use wimp::palette::{BLACK, GREY1, GREY4, WHITE};
use wimp::popups::{MenuContext, MenuEvent, Popups};

use crate::config::Config;
pub use commands::COMMANDS;

const WINDOW_MENU: &str = "Window";

/// What the windows have to do after an input was handled.
pub type Action = wimp::app::Action<Window>;

/// One window.
pub struct Window {
    config: Rc<Config>,
    count: u32,
    furniture: Layout,
    popups: Popups,
    message: Option<String>,
    focused: bool,
}

impl Window {
    pub fn new(config: Rc<Config>) -> Window {
        Window {
            config,
            count: 0,
            furniture: Layout { w: 400, h: 240 },
            popups: Popups::default(),
            message: None,
            focused: true,
        }
    }

    /// The window as [`wimp::app::View::snapshot`] kept it.
    pub fn restore(bytes: &[u8], config: Rc<Config>) -> Option<Window> {
        let count = std::str::from_utf8(bytes).ok()?.trim().parse().ok()?;
        Some(Window {
            count,
            ..Window::new(config)
        })
    }

    pub fn title(&self) -> String {
        "nined".into()
    }

    /// Help text: keys and every command.
    pub fn help_text(config: &Config) -> String {
        commands::help(config)
    }

    /// Handles one input event.
    pub fn handle(&mut self, input: Input) -> Action {
        match input {
            Input::Resize { w, h } => {
                self.furniture = Layout { w, h };
                Action::Redraw
            }
            Input::Focus(focused) => {
                self.focused = focused;
                Action::Redraw
            }
            Input::CloseRequest => Action::Close,
            Input::Press { x, y, button } => {
                self.message = None;
                self.press(x, y, button)
            }
            Input::Motion { x, y } if self.popups.is_open() => {
                self.with_menus(|popups, ctx| popups.motion(x, y, ctx))
            }
            Input::Key(stroke) => self.key(stroke),
            _ => Action::None,
        }
    }

    fn press(&mut self, x: i32, y: i32, button: Button) -> Action {
        if self.popups.is_open() {
            return self.with_menus(|popups, ctx| popups.press(x, y, button, ctx));
        }
        if button == Button::Menu {
            return self.with_menus(|popups, ctx| popups.open(WINDOW_MENU, x, y, ctx));
        }
        match self.furniture.hit(x, y) {
            Some(Part::Back) => Action::Back,
            Some(Part::Close) => Action::Close,
            Some(Part::Toggle) => Action::ToggleSize,
            Some(Part::Title) => Action::Move,
            Some(Part::Resize) => Action::ResizeDrag,
            _ => Action::None,
        }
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
            bounds: Rect::new(0, 0, self.furniture.w, self.furniture.h),
        }
    }

    fn say(&mut self, msg: impl Into<String>) -> Action {
        self.message = Some(msg.into());
        Action::Redraw
    }

    fn status_rect(&self) -> Rect {
        let i = self.furniture.work_inner();
        let h = self.config.font.height + 4;
        Rect::new(i.x, i.bottom() - h, i.w, h)
    }

    /// Draws the whole window.
    pub fn draw(&self, canvas: &mut Canvas) {
        let config = Rc::clone(&self.config);
        let font = &config.font;
        let work = self.furniture.work_inner();
        canvas.fill(work, WHITE);
        let text = format!("Count: {}", self.count);
        font.draw_str(canvas, work.x + 8, work.y + 8, &text, BLACK);
        let status = self.status_rect();
        canvas.fill(status, GREY1);
        canvas.fill(Rect::new(status.x, status.y, status.w, 1), GREY4);
        let line = self
            .popups
            .hover_help(&self.menu_context(&config))
            .or_else(|| self.message.clone())
            .unwrap_or_else(|| "Menu: the window menu".into());
        font.draw_str(canvas, status.x + 4, status.y + 3, &line, BLACK);
        let title = self.title();
        let none = Extent {
            total: 1,
            visible: 1,
            offset: 0,
        };
        let parts = Furniture {
            title: &title,
            focused: self.focused,
            vertical: none,
            horizontal: none,
        };
        furniture::draw(canvas, &self.furniture, font, &parts);
        self.popups.draw(canvas, font);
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

    fn new_window(&mut self) -> Option<Window> {
        Some(Window::new(Rc::clone(&self.config)))
    }

    fn snapshot(&self) -> Option<Vec<u8>> {
        Some(self.count.to_string().into_bytes())
    }

    /// Another browser's window of a shared session: its count here.
    fn absorb(&mut self, snapshot: &[u8]) -> bool {
        match Window::restore(snapshot, Rc::clone(&self.config)) {
            Some(theirs) => {
                self.count = theirs.count;
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests;
