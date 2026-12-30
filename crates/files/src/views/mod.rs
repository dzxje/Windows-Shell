//! A view is a function over a `Ui`: it paints, and in the same pass records what can be clicked. None of them knows about
//! the window or the disk, so all of them can be drawn off screen.
pub mod details;
pub mod float;
pub mod icon;
pub mod list;
pub mod menu;
pub mod side;
pub mod top;

use crate::state::{Act, Role, Spot};
use smooth_compose::painter::{Align, Painter, TextStyle};
use smooth_core::edit::TextBox;
use smooth_shapes::color::{rgb, Color, Palette};
use smooth_shapes::{rect, Rect};

pub struct Ui<'a, 'p> {
    pub p: &'a mut Painter<'p>,
    pub c: Palette,
    /// In the coordinates of what is being painted.
    pub spots: Vec<Spot>,
    /// Where the caret of the focused field is.
    pub caret: Option<Rect>,
}

/// The colour that menus, pills and dialogs are filled with.
pub fn pop(c: &Palette) -> Color {
    rgb(if c.dark { 0x333338 } else { 0xffffff })
}

impl<'a, 'p> Ui<'a, 'p> {
    pub fn new(p: &'a mut Painter<'p>, c: Palette) -> Self {
        Ui { p, c, spots: Vec::new(), caret: None }
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, TextStyle { size, weight, color, align: Align::Left, wrap: false });
    }
    pub fn center(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, TextStyle { size, weight, color, align: Align::Center, wrap: false });
    }
    pub fn right(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.p.text(s, r, TextStyle { size, weight, color, align: Align::Right, wrap: false });
    }
    pub fn wrapped(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color, align: Align) {
        self.p.text(s, r, TextStyle { size, weight, color, align, wrap: true });
    }
    pub fn icon(&self, glyph: char, r: Rect, size: f32, color: Color) {
        self.p.icon(glyph, r, size, color);
    }
    /// A separator of one physical pixel.
    pub fn line(&self, x: f32, y: f32, w: f32) {
        let k = self.p.scale;
        self.p.fill(rect(x, (y * k).round() / k, w, 1.0 / k), 0.0, self.c.line);
    }
    /// The soft fill under what is chosen; the text on it stays in the colour of text. `contrast` draws its edge.
    pub fn chosen(&self, r: Rect, radius: f32, contrast: bool) {
        self.p.fill(r, radius, self.c.raised);
        if contrast {
            self.p.stroke(r, radius, 1.0, self.c.text);
        }
    }
    /// The chosen one of a few that lie in a hollow: it stands out of it.
    pub fn lifted(&self, r: Rect, radius: f32, contrast: bool) {
        if self.c.dark || contrast {
            return self.chosen(r, radius, contrast);
        }
        self.p.fill(r, radius, Color::WHITE);
        self.p.stroke(r, radius, 1.0 / self.p.scale, self.c.rim);
    }
    /// The strong fill of a chosen row. What is on it takes the colour that is returned.
    pub fn picked(&self, r: Rect, radius: f32, contrast: bool) -> Color {
        self.p.fill(r, radius, self.c.accent);
        if contrast {
            self.p.stroke(r, radius, 1.0, self.c.text);
        }
        self.c.on_accent
    }
    pub fn spot(&mut self, r: Rect, act: Act, label: &str, glow: Option<f32>) -> &mut Spot {
        let at = self.spots.len();
        self.spots.push(Spot { r, act, label: label.into(), role: Role::Button, glow });
        &mut self.spots[at]
    }
    /// A button with only a glyph, without a fill until the pointer is on it. One that is off is dim and takes no click.
    pub fn icon_button(&mut self, r: Rect, glyph: char, size: f32, label: &str, act: Act, on: bool) {
        self.icon(glyph, r, size, if on { self.c.text } else { self.c.faint });
        if on {
            self.spot(r, act, label, Some((r.h / 2.0).min(8.0)));
        }
    }
    /// A soft shadow and a rim around something that floats.
    pub fn floating(&self, r: Rect, radius: f32) {
        let strength = if self.c.dark { 0.055 } else { 0.02 };
        for i in 1..=4 {
            let grow = i as f32 * 2.0;
            self.p.fill(r.inset(-grow, -grow).offset(0.0, 3.0), radius + grow, Color::BLACK.alpha(strength));
        }
        self.p.fill(r, radius, pop(&self.c));
        self.p.stroke(r, radius, 1.0, self.c.rim);
    }
    /// The text of a field with its selection, what an input method is composing, and where the caret goes.
    pub fn field(&mut self, a: Rect, t: &TextBox, focused: bool, placeholder: &str, size: f32) {
        let shown = if focused { t.display_text() } else { t.text.clone() };
        if shown.is_empty() {
            self.text(placeholder, a, size, 400, self.c.dim);
        }
        let x = |at: usize| {
            let before: String = shown.chars().take(at).collect();
            self.p.measure(&before, size, 400)
        };
        let caret = x(if focused { t.display_caret() } else { t.caret });
        // Keep the caret in view.
        let shift = if focused { (caret - a.w + 4.0).max(0.0) } else { 0.0 };
        let preedit = focused.then(|| t.preedit_range()).flatten().map(|(l, r)| (x(l), x(r)));
        let (from, to) = t.selection();
        let marked = (focused && preedit.is_none() && from != to).then(|| (x(from), x(to)));
        self.p.clip(a.inset(-1.0, 0.0));
        if let Some((l, r)) = marked {
            self.p.fill(rect(a.x + l - shift, a.cy() - size * 0.7, r - l, size * 1.4), 2.0, self.c.accent.alpha(if self.c.dark { 0.6 } else { 0.35 }));
        }
        if !shown.is_empty() {
            self.text(&shown, rect(a.x - shift, a.y, a.w + shift + 4000.0, a.h), size, 400, self.c.text);
        }
        if let Some((l, r)) = preedit {
            self.p.fill(rect(a.x + l - shift, a.cy() + size * 0.65, (r - l).max(2.0), 1.5), 0.75, self.c.accent);
        }
        self.p.unclip();
        if focused {
            self.caret = Some(rect(a.x + caret - shift, a.cy() - size * 0.7, 1.5, size * 1.4));
        }
    }
}

/// Which character of a field's text is at `x`, counted from where the text starts in a field `width` wide.
pub fn char_at(shared: &smooth_compose::painter::Shared, t: &TextBox, x: f32, width: f32, size: f32) -> usize {
    let before = shared.measure(&t.before(t.caret), size, 400, None).0;
    let shift = (before - width + 4.0).max(0.0);
    shared.char_at(&t.text, size, 400, x + shift)
}
