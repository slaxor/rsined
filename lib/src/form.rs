//! A box with text fields over the middle of the window, and buttons
//! that fill in the last field: for a scan, its targets and options,
//! with a button for each of the user's scans. Tab moves between the
//! fields, Return takes the box, Escape leaves it.

use wimp::button;
use wimp::canvas::{Canvas, Rect};
use wimp::field::TextField;
use wimp::font::Font;
use wimp::input::{Button, Input};
use wimp::keymap::Key;
use wimp::palette::{BLACK, CREAM, GREY1};

const PAD: i32 = 8;
const WIDTH: i32 = 600;
const CANCEL: &str = "Cancel";

/// What a [`Form`] makes of an input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormEvent {
    None,
    Redraw,
    Cancelled,
    /// The fields' texts, in order.
    Done(Vec<String>),
}

/// The box while it is open.
pub struct Form {
    title: String,
    ok: String,
    fields: Vec<(String, TextField)>,
    focus: usize,
    /// Names of buttons and what they put into the last field.
    presets: Vec<(String, String)>,
}

struct Geometry {
    panel: Rect,
    title: Rect,
    fields: Vec<Rect>,
    presets: Vec<Rect>,
    ok: Rect,
    cancel: Rect,
}

impl Form {
    /// A box called `title`, its button that goes ahead called `ok`.
    pub fn new(title: &str, ok: &str) -> Form {
        Form {
            title: title.into(),
            ok: ok.into(),
            fields: Vec::new(),
            focus: 0,
            presets: Vec::new(),
        }
    }

    pub fn field(mut self, label: &str, text: &str) -> Form {
        self.fields.push((label.into(), TextField::new(text)));
        self
    }

    pub fn preset(mut self, name: &str, text: &str) -> Form {
        self.presets.push((name.into(), text.into()));
        self
    }

    /// Handles input while the box is open; `bounds` is the window.
    pub fn handle(&mut self, input: Input, bounds: Rect, font: &Font) -> FormEvent {
        match input {
            Input::Char(c) if !c.is_control() => {
                self.fields[self.focus].1.insert(c);
                FormEvent::Redraw
            }
            Input::Key(stroke) => match stroke.key {
                Key::Return => self.done(),
                Key::Escape => FormEvent::Cancelled,
                Key::Tab | Key::Down | Key::Up => {
                    self.turn(stroke.shift || stroke.key == Key::Up);
                    FormEvent::Redraw
                }
                _ if self.fields[self.focus].1.key(stroke) => FormEvent::Redraw,
                _ => FormEvent::None,
            },
            Input::Press {
                x,
                y,
                button: Button::Select | Button::Adjust,
            } => self.press(x, y, bounds, font),
            Input::CloseRequest => FormEvent::Cancelled,
            _ => FormEvent::None,
        }
    }

    fn done(&self) -> FormEvent {
        let texts = self.fields.iter().map(|(_, field)| field.text().into());
        FormEvent::Done(texts.collect())
    }

    fn turn(&mut self, back: bool) {
        let count = self.fields.len();
        let step = if back { count - 1 } else { 1 };
        self.focus = (self.focus + step) % count;
    }

    fn press(&mut self, x: i32, y: i32, bounds: Rect, font: &Font) -> FormEvent {
        let g = self.geometry(bounds, font);
        let hit = |rects: &[Rect]| rects.iter().position(|r| r.contains(x, y));
        if g.ok.contains(x, y) {
            return self.done();
        }
        if g.cancel.contains(x, y) {
            return FormEvent::Cancelled;
        }
        if let Some(i) = hit(&g.fields) {
            self.focus = i;
            self.fields[i].1.click(x, g.fields[i], font);
            return FormEvent::Redraw;
        }
        if let (Some(i), Some((_, field))) = (hit(&g.presets), self.fields.last_mut()) {
            field.set(&self.presets[i].1);
            return FormEvent::Redraw;
        }
        FormEvent::None
    }

    fn geometry(&self, bounds: Rect, font: &Font) -> Geometry {
        let row = button::height(font);
        let w = WIDTH.min(bounds.w - 2 * PAD);
        let labels = self.fields.iter().map(|(label, _)| font.str_width(label));
        let indent = labels.max().unwrap_or(0) + 2 * PAD;
        let names: Vec<&str> = self.presets.iter().map(|(name, _)| name.as_str()).collect();
        let presets_y = row + PAD + self.fields.len() as i32 * (row + PAD);
        let presets = flow(&names, Rect::new(PAD, presets_y, w - 2 * PAD, 0), font);
        let below = presets.last().map_or(presets_y, |r| r.bottom() + PAD);
        let h = below + row + 2 * PAD;
        let x = bounds.x + (bounds.w - w) / 2;
        let y = bounds.y + (bounds.h - h) / 2;
        let ok_w = button::width(font, &self.ok);
        let cancel_w = button::width(font, CANCEL);
        let buttons_y = y + below + PAD / 2;
        let ok = Rect::new(x + w - PAD - ok_w, buttons_y, ok_w, row);
        Geometry {
            panel: Rect::new(x, y, w, h),
            title: Rect::new(x + 1, y + 1, w - 2, row - 2),
            fields: (0..self.fields.len() as i32)
                .map(|i| {
                    Rect::new(
                        x + indent,
                        y + row + PAD + i * (row + PAD),
                        w - indent - PAD,
                        row,
                    )
                })
                .collect(),
            presets: presets
                .into_iter()
                .map(|r| Rect::new(x + r.x, y + r.y, r.w, r.h))
                .collect(),
            cancel: Rect::new(ok.x - 2 * PAD - cancel_w, buttons_y, cancel_w, row),
            ok,
        }
    }

    /// Draws the box over the window.
    pub fn draw(&self, canvas: &mut Canvas, bounds: Rect, font: &Font) {
        let g = self.geometry(bounds, font);
        canvas.fill(g.panel, GREY1);
        canvas.frame(g.panel, BLACK);
        canvas.fill(g.title, CREAM);
        let title_x = g.title.x + (g.title.w - font.str_width(&self.title)) / 2;
        let inset = (g.title.h - font.height) / 2;
        font.draw_str(canvas, title_x, g.title.y + inset, &self.title, BLACK);
        for (i, (r, (label, field))) in g.fields.iter().zip(&self.fields).enumerate() {
            let y = r.y + (r.h - font.height) / 2;
            font.draw_str(canvas, g.panel.x + PAD, y, label, BLACK);
            field.draw(canvas, *r, font, i == self.focus);
        }
        for (r, (name, _)) in g.presets.iter().zip(&self.presets) {
            button::draw(canvas, *r, font, name, false);
        }
        button::draw(canvas, g.cancel, font, CANCEL, false);
        button::draw(canvas, g.ok, font, &self.ok, true);
    }
}

/// Buttons called `names` from the top left of `area` on, as many in a
/// row as its width holds.
pub fn flow(names: &[&str], area: Rect, font: &Font) -> Vec<Rect> {
    let (mut x, mut y) = (area.x, area.y);
    let row = button::height(font);
    names
        .iter()
        .map(|name| {
            let w = button::width(font, name);
            if x > area.x && x + w > area.right() {
                x = area.x;
                y += row + PAD / 2;
            }
            let r = Rect::new(x, y, w, row);
            x += w + PAD / 2;
            r
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wimp::keymap::Stroke;

    const BOUNDS: Rect = Rect::new(0, 0, 700, 500);

    fn scan_form() -> Form {
        Form::new("Scan", "Start")
            .field("Targets", "10.0.0.1")
            .field("Options", "-sV")
            .preset("Ping sweep", "-sn")
    }

    fn key(key: Key) -> Input {
        Input::Key(Stroke::plain(key))
    }

    fn click(r: Rect) -> Input {
        Input::Press {
            x: r.x + 2,
            y: r.y + 2,
            button: Button::Select,
        }
    }

    #[test]
    fn inputs_change_or_end_it() {
        let font = Font::spleen();
        let g = scan_form().geometry(BOUNDS, &font);
        let done = |a: &str, b: &str| FormEvent::Done(vec![a.into(), b.into()]);
        let cases: [(&str, Vec<Input>, FormEvent); 6] = [
            ("as it is", vec![key(Key::Return)], done("10.0.0.1", "-sV")),
            (
                "typing",
                vec![Input::Char('0'), key(Key::Return)],
                done("10.0.0.10", "-sV"),
            ),
            (
                "typing after Tab",
                vec![key(Key::Tab), Input::Char('C'), key(Key::Return)],
                done("10.0.0.1", "-sVC"),
            ),
            (
                "a preset",
                vec![click(g.presets[0]), click(g.ok)],
                done("10.0.0.1", "-sn"),
            ),
            ("cancel", vec![click(g.cancel)], FormEvent::Cancelled),
            ("escape", vec![key(Key::Escape)], FormEvent::Cancelled),
        ];
        for (name, inputs, want) in cases {
            let mut form = scan_form();
            let last = inputs
                .into_iter()
                .map(|input| form.handle(input, BOUNDS, &font))
                .last();
            assert_eq!(last, Some(want), "{name}");
        }
    }

    #[test]
    fn buttons_flow_into_rows() {
        let font = Font::spleen();
        let area = Rect::new(10, 10, 250, 0);
        let rects = flow(&["Ping sweep", "Services", "SNMP"], area, &font);
        assert_eq!(rects[0].y, rects[1].y);
        assert!(rects[2].y > rects[1].y);
        assert!(rects.iter().all(|r| r.x >= 10 && r.right() <= 260));
    }
}
