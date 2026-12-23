//! The mouse, scrolling, and where the parts of the window are.

use std::collections::BTreeSet;

use wimp::canvas::Rect;
use wimp::command::Call;
use wimp::furniture::{self, Extent, Part};
use wimp::input::Button;

use super::{Action, Window};
use crate::form::flow;
use crate::page::{Node, Point};

const WINDOW_MENU: &str = "Window";
/// Width of the details pane, at most half the window.
const PANE: i32 = 352;
pub(super) const PAD: i32 = 8;
/// What a click on a scroll arrow or a turn of the wheel moves.
const STEP: i32 = 40;
const WHEEL_LINES: i32 = 3;
/// How far the pointer moves before a click becomes a drag.
const SLACK: i32 = 4;

/// What moving the pointer does while a button is held.
pub(super) enum Drag {
    /// The selection follows the pointer.
    Nodes {
        from: (i32, i32),
        origins: Vec<(Node, Point)>,
        moving: bool,
    },
    /// Selects what a rectangle on the page touches, besides `kept`.
    Band {
        from: (i32, i32),
        to: (i32, i32),
        kept: BTreeSet<Node>,
    },
    /// Moves a slider; `grab` is where on it the pointer is.
    Slider { vertical: bool, grab: i32 },
}

/// Where things are, in window coordinates.
impl Window {
    pub(super) fn status_rect(&self) -> Rect {
        let i = self.furniture.work_inner();
        let h = self.config.font.height + 4;
        Rect::new(i.x, i.bottom() - h, i.w, h)
    }

    /// The details pane, empty while hidden.
    pub(super) fn pane_rect(&self) -> Rect {
        let i = self.furniture.work_inner();
        let w = if self.details { PANE.min(i.w / 2) } else { 0 };
        Rect::new(i.right() - w, i.y, w, i.h - self.status_rect().h)
    }

    /// The part of the window that shows the map.
    pub(super) fn view_rect(&self) -> Rect {
        let i = self.furniture.work_inner();
        Rect::new(
            i.x,
            i.y,
            i.w - self.pane_rect().w,
            i.h - self.status_rect().h,
        )
    }

    /// The buttons that scan what is selected, by the scans' names.
    pub(super) fn scan_buttons(&self) -> Vec<(String, Rect)> {
        let pane = self.pane_rect();
        if self.selection.is_empty() || pane.is_empty() {
            return Vec::new();
        }
        let names: Vec<&str> = self.offered().iter().map(|p| p.name.as_str()).collect();
        let top = pane.y + 2 * PAD + self.config.font.height;
        let area = Rect::new(pane.x + PAD, top, pane.w - 2 * PAD, 0);
        let rects = flow(&names, area, &self.config.font);
        names.into_iter().map(Into::into).zip(rects).collect()
    }

    /// The part of the pane below the buttons.
    pub(super) fn text_rect(&self) -> Rect {
        let pane = self.pane_rect();
        let title = pane.y + 2 * PAD + self.config.font.height;
        let buttons = self.scan_buttons();
        let top = buttons.last().map_or(title, |(_, r)| r.bottom() + PAD);
        Rect::new(pane.x + PAD, top, pane.w - 2 * PAD, pane.bottom() - top)
    }

    /// The scroll bar's view of the page along one axis.
    pub(super) fn extent(&self, vertical: bool) -> Extent {
        let view = self.view_rect();
        if vertical {
            Extent {
                total: self.map.size.1,
                visible: view.h,
                offset: self.scroll.1,
            }
        } else {
            Extent {
                total: self.map.size.0,
                visible: view.w,
                offset: self.scroll.0,
            }
        }
    }

    /// A window position as one on the page.
    fn on_page(&self, x: i32, y: i32) -> (i32, i32) {
        let view = self.view_rect();
        (x - view.x + self.scroll.0, y - view.y + self.scroll.1)
    }
}

impl Window {
    pub(super) fn press(&mut self, x: i32, y: i32, button: Button) -> Action {
        if self.popups.is_open() {
            return self.with_menus(|popups, ctx| popups.press(x, y, button, ctx));
        }
        if button == Button::Menu {
            self.select_for_menu(x, y);
            let opened = self.with_menus(|popups, ctx| popups.open(WINDOW_MENU, x, y, ctx));
            return Action::Redraw.and(opened);
        }
        match self.furniture.hit(x, y) {
            Some(Part::Back) => Action::Back,
            Some(Part::Close) => self.close(),
            Some(Part::Toggle) => Action::ToggleSize,
            Some(Part::Title) => Action::Move,
            Some(Part::Resize) => Action::ResizeDrag,
            Some(Part::Up) => self.scroll_by(0, -STEP),
            Some(Part::Down) => self.scroll_by(0, STEP),
            Some(Part::Left) => self.scroll_by(-STEP, 0),
            Some(Part::Right) => self.scroll_by(STEP, 0),
            Some(Part::VWell) => self.press_well(true, y),
            Some(Part::HWell) => self.press_well(false, x),
            Some(Part::Work) => self.press_work(x, y, button),
            None => Action::None,
        }
    }

    /// The menu is for what it opens on, as in the Filer.
    fn select_for_menu(&mut self, x: i32, y: i32) {
        if let Some(node) = self.node_at(x, y)
            && !self.selection.contains(&node)
        {
            self.select([node].into());
        }
    }

    pub(super) fn select(&mut self, nodes: BTreeSet<Node>) {
        self.selection = nodes;
        self.details_top = 0;
    }

    fn node_at(&self, x: i32, y: i32) -> Option<Node> {
        if !self.view_rect().contains(x, y) {
            return None;
        }
        let (x, y) = self.on_page(x, y);
        self.map.hit(x, y)
    }

    fn press_work(&mut self, x: i32, y: i32, button: Button) -> Action {
        if self.view_rect().contains(x, y) {
            return self.press_view(x, y, button);
        }
        let pressed = self
            .scan_buttons()
            .into_iter()
            .find(|(_, r)| r.contains(x, y));
        match pressed {
            Some((name, _)) => self.run(&[Call::new("SCAN").with(name)]),
            None => Action::Redraw,
        }
    }

    /// Select picks a node, Adjust adds or takes one; from the
    /// background they draw a rectangle that does the same.
    fn press_view(&mut self, x: i32, y: i32, button: Button) -> Action {
        let adjust = button == Button::Adjust;
        let at = self.on_page(x, y);
        let Some(node) = self.node_at(x, y) else {
            if !adjust {
                self.select(BTreeSet::new());
            }
            self.drag = Some(Drag::Band {
                from: at,
                to: at,
                kept: self.selection.clone(),
            });
            return Action::Redraw;
        };
        if adjust && self.selection.remove(&node) {
            return Action::Redraw;
        }
        if adjust {
            self.selection.insert(node);
        } else if !self.selection.contains(&node) {
            self.select([node].into());
        }
        self.drag = Some(Drag::Nodes {
            from: at,
            origins: self.places(),
            moving: false,
        });
        Action::Redraw
    }

    /// Where the selected nodes are.
    fn places(&self) -> Vec<(Node, Point)> {
        self.selection
            .iter()
            .filter_map(|node| Some((*node, self.map.place(node)?)))
            .collect()
    }

    /// A double click asks how to scan; on the background, what.
    pub(super) fn double_click(&mut self, x: i32, y: i32) -> Action {
        if self.popups.is_open() || !self.view_rect().contains(x, y) {
            return Action::None;
        }
        self.drag = None;
        self.ask_scan()
    }

    pub(super) fn release(&mut self) -> Action {
        match self.drag.take() {
            Some(Drag::Band { .. }) => Action::Redraw,
            _ => Action::None,
        }
    }

    pub(super) fn motion(&mut self, x: i32, y: i32) -> Action {
        if self.popups.is_open() {
            return self.with_menus(|popups, ctx| popups.motion(x, y, ctx));
        }
        let at = self.on_page(x, y);
        match self.drag.take() {
            None => Action::None,
            Some(Drag::Slider { vertical, grab }) => {
                self.drag = Some(Drag::Slider { vertical, grab });
                self.slide(vertical, if vertical { y } else { x } - grab)
            }
            Some(Drag::Band { from, kept, .. }) => {
                let touched = self.map.within(spanned(from, at));
                self.select(kept.union(&touched).copied().collect());
                self.drag = Some(Drag::Band { from, to: at, kept });
                Action::Redraw
            }
            Some(Drag::Nodes {
                from,
                origins,
                moving,
            }) => {
                let (dx, dy) = (at.0 - from.0, at.1 - from.1);
                let moving = moving || dx.abs().max(dy.abs()) >= SLACK;
                let action = if moving {
                    self.move_nodes(&origins, dx, dy)
                } else {
                    Action::None
                };
                self.drag = Some(Drag::Nodes {
                    from,
                    origins,
                    moving,
                });
                action
            }
        }
    }

    fn move_nodes(&mut self, origins: &[(Node, Point)], dx: i32, dy: i32) -> Action {
        for (node, origin) in origins {
            let at = Point {
                x: (origin.x + dx).max(0),
                y: (origin.y + dy).max(0),
            };
            self.page.place(node, Some(at));
        }
        self.changed()
    }

    /// The rectangle being drawn, on the page.
    pub(super) fn band(&self) -> Option<Rect> {
        match &self.drag {
            Some(Drag::Band { from, to, .. }) if from != to => Some(spanned(*from, *to)),
            _ => None,
        }
    }
}

/// Scrolling.
impl Window {
    pub(super) fn scroll_by(&mut self, dx: i32, dy: i32) -> Action {
        let (w, h) = self.map.size;
        let view = self.view_rect();
        self.scroll = (
            (self.scroll.0 + dx).min(w - view.w).max(0),
            (self.scroll.1 + dy).min(h - view.h).max(0),
        );
        Action::Redraw
    }

    /// The wheel scrolls what the pointer is on, sideways with Shift.
    pub(super) fn wheel(&mut self, lines: i32) -> Action {
        if self.popups.is_open() {
            return Action::None;
        }
        if self.pane_rect().contains(self.pointer.0, self.pointer.1) {
            let last = self.details_lines().len().saturating_sub(self.rows());
            let top = self
                .details_top
                .saturating_add_signed((lines * WHEEL_LINES) as isize);
            self.details_top = top.min(last);
            return Action::Redraw;
        }
        if self.shift {
            self.scroll_by(lines * STEP, 0)
        } else {
            self.scroll_by(0, lines * STEP)
        }
    }

    /// How many lines of details fit.
    pub(super) fn rows(&self) -> usize {
        (self.text_rect().h / self.config.font.height).max(1) as usize
    }

    /// A press in a well grabs the slider or pages towards the pointer.
    fn press_well(&mut self, vertical: bool, at: i32) -> Action {
        let part = if vertical { Part::VWell } else { Part::HWell };
        let extent = self.extent(vertical);
        let slider = furniture::slider(self.furniture.rect(part), extent, vertical);
        let (start, end) = if vertical {
            (slider.y, slider.bottom())
        } else {
            (slider.x, slider.right())
        };
        let page = |by: i32| if vertical { (0, by) } else { (by, 0) };
        if (start..end).contains(&at) {
            self.drag = Some(Drag::Slider {
                vertical,
                grab: at - start,
            });
            return Action::None;
        }
        let (dx, dy) = page(if at < start {
            -extent.visible
        } else {
            extent.visible
        });
        self.scroll_by(dx, dy)
    }

    /// Puts a slider's start at `edge`.
    fn slide(&mut self, vertical: bool, edge: i32) -> Action {
        let part = if vertical { Part::VWell } else { Part::HWell };
        let well = self.furniture.rect(part);
        let offset = furniture::offset_at(well, self.extent(vertical), vertical, edge);
        if vertical {
            self.scroll.1 = offset;
        } else {
            self.scroll.0 = offset;
        }
        self.scroll_by(0, 0)
    }
}

/// The rectangle between two corners.
fn spanned(a: (i32, i32), b: (i32, i32)) -> Rect {
    Rect::new(
        a.0.min(b.0),
        a.1.min(b.1),
        (a.0 - b.0).abs() + 1,
        (a.1 - b.1).abs() + 1,
    )
}
