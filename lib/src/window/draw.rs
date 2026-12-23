//! Drawing the window, back to front: the map, the details pane, the
//! status line, the furniture, what is open on top.

use std::rc::Rc;

use wimp::button;
use wimp::canvas::{Canvas, Rect};
use wimp::furniture::{self, Furniture};
use wimp::palette::{ARMY_GREEN, BLACK, DARK_BLUE, GREY1, GREY2, GREY3, GREY4, ORANGE, WHITE};

use super::pointer::PAD;
use super::{Overlay, Window};
use crate::details::{self, Line};
use crate::icons::Icon;
use crate::map::{HOST, ICON};
use crate::page::{Host, Node};

const FIRST_STEPS: &str = "\
Menu > Discover looks for hosts in a network.

Select a host or network to see what is known about it and to scan it \
closer; a double click asks for the options first.

Drag moves, Adjust adds to the selection, Menu has the rest.";

impl Window {
    /// Draws the whole window.
    pub fn draw(&self, canvas: &mut Canvas) {
        canvas.fill(self.view_rect(), WHITE);
        self.draw_map(canvas);
        self.draw_pane(canvas);
        self.draw_status(canvas);
        let title = self.title();
        let parts = Furniture {
            title: &title,
            focused: self.focused,
            vertical: self.extent(true),
            horizontal: self.extent(false),
        };
        furniture::draw(canvas, &self.furniture, &self.config.font, &parts);
        self.draw_overlay(canvas);
        self.popups.draw(canvas, &self.config.font);
    }

    /// `r` on the page as a rectangle in the window.
    fn in_window(&self, r: Rect) -> Rect {
        let view = self.view_rect();
        Rect::new(
            r.x + view.x - self.scroll.0,
            r.y + view.y - self.scroll.1,
            r.w,
            r.h,
        )
    }

    fn draw_map(&self, canvas: &mut Canvas) {
        for wire in &self.map.wires {
            canvas.fill(self.in_window(*wire), GREY4);
        }
        for route in &self.map.routes {
            canvas.fill(self.in_window(*route), ARMY_GREEN);
        }
        for node in self.page.nodes() {
            match node {
                Node::Network(_) => self.draw_network(canvas, &node),
                Node::Host(addr) => {
                    if let Some(host) = self.page.hosts.get(&addr) {
                        let icon = Icon::of(&self.page, addr, host);
                        self.draw_host(canvas, &node, host, icon);
                    }
                }
            }
        }
        if let Some(band) = self.band() {
            canvas.frame(self.in_window(band), BLACK);
        }
    }

    fn draw_network(&self, canvas: &mut Canvas, node: &Node) {
        let Node::Network(net) = node else { return };
        let (Some(bus), Some(area)) = (self.map.networks.get(net), self.map.area(node)) else {
            return;
        };
        let colour = if self.is_scanned(node) {
            ORANGE
        } else {
            DARK_BLUE
        };
        canvas.fill(self.in_window(*bus), colour);
        let title = match self.page.label(node) {
            Some(label) => format!("{label} ({net})"),
            None => net.to_string(),
        };
        let at = self.in_window(area);
        self.draw_name(
            canvas,
            at.x,
            at.y,
            &title,
            BLACK,
            self.selection.contains(node),
        );
    }

    fn draw_host(&self, canvas: &mut Canvas, node: &Node, host: &Host, icon: Icon) {
        let Some(area) = self.map.area(node) else {
            return;
        };
        let r = self.in_window(area);
        icon.draw(canvas, r.x, r.y, host.up);
        if self.is_scanned(node) {
            canvas.frame(Rect::new(r.x - 2, r.y - 1, ICON.0 + 4, ICON.1 + 2), ORANGE);
        }
        let ink = if host.up { BLACK } else { GREY3 };
        let (name, below) = match host.name() {
            Some(name) => (name.to_owned(), node.to_string()),
            None => (node.to_string(), vendor(host)),
        };
        let x = r.x + ICON.0 + PAD;
        let fits = ((HOST.0 - ICON.0 - PAD) / self.config.font.width) as usize;
        let selected = self.selection.contains(node);
        self.draw_name(canvas, x, r.y, &shortened(&name, fits), ink, selected);
        let small = if host.up { GREY4 } else { GREY2 };
        let y = r.y + self.config.font.height;
        self.config
            .font
            .draw_str(canvas, x, y, &shortened(&below, fits), small);
    }

    /// A name on the map, inverted if it is selected.
    fn draw_name(&self, canvas: &mut Canvas, x: i32, y: i32, name: &str, ink: u32, selected: bool) {
        let font = &self.config.font;
        let ink = if selected {
            let r = Rect::new(x - 2, y, font.str_width(name) + 4, font.height);
            canvas.fill(r, BLACK);
            WHITE
        } else {
            ink
        };
        font.draw_str(canvas, x, y, name, ink);
    }

    fn is_scanned(&self, node: &Node) -> bool {
        self.scans.iter().any(|scan| scan.is_on(node))
    }

    /// The details of the one node selected, or what to say instead.
    pub(super) fn details_lines(&self) -> Vec<Line> {
        let width = (self.text_rect().w / self.config.font.width).max(1) as usize;
        match self.selection.first() {
            Some(node) if self.selection.len() == 1 => details::of(&self.page, node, width),
            Some(_) => Vec::new(),
            None => FIRST_STEPS
                .lines()
                .flat_map(|paragraph| details::wrap(paragraph, width))
                .map(|text| Line { text, ink: BLACK })
                .collect(),
        }
    }

    fn pane_title(&self) -> String {
        match self.selection.first() {
            None => "nined".into(),
            Some(node) if self.selection.len() == 1 => match node {
                Node::Host(addr) => self
                    .page
                    .hosts
                    .get(addr)
                    .and_then(Host::name)
                    .map_or_else(|| node.to_string(), Into::into),
                Node::Network(_) => self
                    .page
                    .label(node)
                    .map_or_else(|| node.to_string(), Into::into),
            },
            Some(_) => format!("{} selected", self.selection.len()),
        }
    }

    fn draw_pane(&self, canvas: &mut Canvas) {
        let pane = self.pane_rect();
        if pane.is_empty() {
            return;
        }
        let font = &self.config.font;
        canvas.fill(pane, GREY1);
        canvas.fill(Rect::new(pane.x, pane.y, 1, pane.h), BLACK);
        let fits = ((pane.w - 2 * PAD) / font.width) as usize;
        let title = shortened(&self.pane_title(), fits);
        font.draw_str(canvas, pane.x + PAD, pane.y + PAD, &title, DARK_BLUE);
        for (name, r) in self.scan_buttons() {
            button::draw(canvas, r, font, &name, false);
        }
        let r = self.text_rect();
        let lines = self.details_lines();
        let shown = lines.iter().skip(self.details_top).take(self.rows());
        for (i, line) in shown.enumerate() {
            let y = r.y + i as i32 * font.height;
            font.draw_str(canvas, r.x, y, &line.text, line.ink);
        }
        self.draw_pane_bar(canvas, lines.len());
    }

    /// A slim mark at the pane's edge for where in the details it is.
    fn draw_pane_bar(&self, canvas: &mut Canvas, lines: usize) {
        let (r, rows) = (self.text_rect(), self.rows());
        if lines <= rows {
            return;
        }
        let share = |n: usize| (r.h as usize * n / lines) as i32;
        let bar = Rect::new(r.right() + 1, r.y + share(self.details_top), 4, share(rows));
        canvas.fill(bar, GREY4);
    }

    fn draw_status(&self, canvas: &mut Canvas) {
        let config = Rc::clone(&self.config);
        let r = self.status_rect();
        canvas.fill(r, GREY1);
        canvas.fill(Rect::new(r.x, r.y, r.w, 1), GREY4);
        let line = self
            .popups
            .hover_help(&self.menu_context(&config))
            .or_else(|| self.message.clone())
            .or_else(|| self.progress())
            .unwrap_or_else(|| self.summary());
        config.font.draw_str(canvas, r.x + 4, r.y + 3, &line, BLACK);
    }

    fn summary(&self) -> String {
        let hosts = &self.page.hosts;
        let up = hosts.values().filter(|host| host.up).count();
        let networks = self.page.networks.len();
        format!("{networks} networks, {} hosts, {up} up", hosts.len())
    }

    fn draw_overlay(&self, canvas: &mut Canvas) {
        let (bounds, font) = (self.bounds(), &self.config.font);
        match &self.overlay {
            Some(Overlay::Form(form, _)) => form.draw(canvas, bounds, font),
            Some(Overlay::Picker(picker, _)) => picker.draw(canvas, bounds, font),
            Some(Overlay::Closing(dialog)) => dialog.draw(canvas, bounds, font),
            None => {}
        }
    }
}

fn vendor(host: &Host) -> String {
    host.mac
        .as_ref()
        .map(|mac| mac.vendor.clone())
        .unwrap_or_default()
}

/// `text` cut to `fits` characters, with a mark if some are missing.
fn shortened(text: &str, fits: usize) -> String {
    if text.chars().count() <= fits {
        return text.into();
    }
    let kept: String = text.chars().take(fits.saturating_sub(2)).collect();
    format!("{kept}..")
}
