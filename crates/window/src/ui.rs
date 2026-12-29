//! What views draw with. A view paints itself and in the same pass writes down what can be clicked.
use crate::look::Look;
use smooth_compose::{Align, Painter, TextStyle};
use smooth_shapes::color::{Color, Palette};
use smooth_shapes::{rect, Rect};
use std::fmt::Debug;

pub const RADIUS: f32 = 12.0;
pub const SMALL: f32 = 8.0;
pub const SWITCH_W: f32 = 38.0;

/// What the controls need to know about what is shown.
pub trait Model {
    /// Everything a click or a key can mean.
    type Act: Clone + PartialEq + Debug + 'static;
    /// Vietnamese, or else English.
    fn vi(&self) -> bool;
    fn look(&self) -> &Look;
    fn hover(&self) -> Option<&Self::Act>;
    fn down(&self) -> Option<&Self::Act>;
}

/// What a screen reader is told a place is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Button,
    Switch(bool),
    /// One of several, with whether it is the chosen one.
    Choice(bool),
    /// A row or a page in a list, with whether it is the chosen one.
    Item(bool),
    Slider,
    Edit,
    /// Only to be read, such as the card of a question.
    Text,
}

/// Something that can be clicked, reached with Tab and read out.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot<A> {
    pub r: Rect,
    pub radius: f32,
    pub act: A,
    pub name: String,
    pub role: Role,
}

pub struct Ui<'a, 'b, M: Model> {
    pub p: &'a mut Painter<'b>,
    pub st: &'a M,
    pub pal: Palette,
    pub spots: Vec<Spot<M::Act>>,
    /// Where the page scrolls, and how high all of it is.
    pub port: Rect,
    pub tall: f32,
    /// Files whose icons are missing.
    pub wanted: Vec<String>,
    clip: Option<Rect>,
}

impl<'a, 'b, M: Model> Ui<'a, 'b, M> {
    pub fn new(p: &'a mut Painter<'b>, st: &'a M) -> Self {
        Self { p, st, pal: st.look().pal, spots: vec![], port: Rect::default(), tall: 0.0, wanted: vec![], clip: None }
    }
    /// The text in the language of the window.
    pub fn t<'t>(&self, vi: &'t str, en: &'t str) -> &'t str {
        if self.st.vi() {
            vi
        } else {
            en
        }
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color, align: Align) {
        self.p.text(s, r, TextStyle { size, weight, align, color, wrap: false });
    }
    pub fn paragraph(&self, s: &str, r: Rect, size: f32, color: Color) {
        self.p.text(s, r, TextStyle { size, weight: 400, align: Align::Left, color, wrap: true });
    }
    pub fn hovers(&self, act: &M::Act) -> bool {
        self.st.hover() == Some(act)
    }
    pub fn spot(&mut self, r: Rect, radius: f32, act: M::Act, name: &str) {
        self.spot_as(r, radius, act, name, Role::Button);
    }
    pub fn spot_as(&mut self, r: Rect, radius: f32, act: M::Act, name: &str, role: Role) {
        let r = match self.clip {
            Some(c) => {
                let (x, y) = (r.x.max(c.x), r.y.max(c.y));
                rect(x, y, r.right().min(c.right()) - x, r.bottom().min(c.bottom()) - y)
            }
            None => r,
        };
        if r.w > 0.0 && r.h > 0.0 {
            self.spots.push(Spot { r, radius, act, name: name.into(), role });
        }
    }
    pub fn clip(&mut self, r: Rect) {
        self.p.clip(r);
        self.clip = Some(r);
    }
    pub fn unclip(&mut self) {
        self.p.unclip();
        self.clip = None;
    }
    /// One physical pixel.
    pub fn hair(&self) -> f32 {
        1.0 / self.p.scale
    }
    /// A separator from `x` to the right, on the pixel at `y`.
    pub fn hairline(&self, x: f32, y: f32, w: f32) {
        let y = (y * self.p.scale).round() / self.p.scale;
        self.p.fill(rect(x, y, w, self.hair()), 0.0, self.pal.line);
    }
    /// A box for things that belong together: a faint fill and a hairline around it.
    pub fn card(&self, r: Rect) {
        self.p.fill(r, RADIUS, self.pal.card);
        let width = if self.st.look().contrast { 1.0 } else { self.hair() };
        self.p.stroke(r, RADIUS, width, self.pal.line);
    }
    /// The soft fill under what is chosen. The text on it stays in the colour of text.
    pub fn chosen(&self, r: Rect, radius: f32) {
        if self.st.look().contrast {
            self.p.fill(r, radius, self.pal.raised);
            self.p.stroke(r, radius, 1.0, self.pal.line);
        } else {
            self.p.fill(r, radius, self.pal.raised);
        }
    }
    /// The strong fill of a chosen row. What is on it takes the colour that is returned.
    pub fn picked(&self, r: Rect, radius: f32) -> Color {
        self.p.fill(r, radius, self.pal.accent);
        self.pal.on_accent
    }
    /// Stands in for the icon of a program that has none: the first letter of its name on a colour that stays the same for it.
    pub fn letter(&self, r: Rect, name: &str, k: f32) {
        let hue = name.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b))) % 360;
        let back = Color::from_hsl(hue as f32, 0.45, 0.48);
        self.p.fill(r, r.h * 0.24, back.alpha(k));
        let first: String = name.trim().chars().take(1).flat_map(char::to_uppercase).collect();
        self.text(&first, r.inset(-4.0, -4.0), r.h * 0.58, 600, Color::WHITE.alpha(k), Align::Center);
    }
    /// A soft shadow under something that floats.
    pub fn shadow(&self, r: Rect, radius: f32) {
        let strength = if self.pal.dark { 0.06 } else { 0.022 };
        for i in 1..=4 {
            let grow = i as f32 * 2.0;
            self.p.fill(r.inset(-grow, -grow).offset(0.0, 3.0), radius + grow, Color::BLACK.alpha(strength));
        }
    }
    /// The shade under something the pointer is on or that is held down.
    pub fn glow(&self, r: Rect, radius: f32, act: &M::Act) {
        if self.hovers(act) {
            self.p.fill(r, radius, self.pal.glow);
            if self.st.down() == Some(act) {
                self.p.fill(r, radius, self.pal.glow);
            }
        }
    }
    pub fn button_width(&self, label: &str, icon: bool) -> f32 {
        (self.p.measure(label, 13.0, 500) + if icon { 48.0 } else { 28.0 }).ceil()
    }
    /// `strong` is the one thing to do. Without `able` it is only a picture of a button.
    #[allow(clippy::too_many_arguments)]
    pub fn button(&mut self, r: Rect, icon: Option<char>, label: &str, act: M::Act, strong: Option<Color>, able: bool) {
        let contrast = self.st.look().contrast;
        let ink = match (able, strong) {
            (false, _) if contrast => self.pal.faint,
            (false, _) => self.pal.faint.alpha(self.pal.faint.a * 0.75),
            (true, Some(c)) if c == self.pal.accent => self.pal.on_accent,
            (true, Some(_)) => {
                if self.pal.dark && !contrast {
                    smooth_shapes::color::rgb(0x101014)
                } else {
                    self.pal.solid
                }
            }
            (true, None) => self.pal.text,
        };
        let quiet = self.pal.track.alpha(if able || contrast { self.pal.track.a } else { self.pal.track.a * 0.45 });
        self.p.fill(r, SMALL, strong.filter(|_| able).unwrap_or(quiet));
        if contrast {
            self.p.stroke(r, SMALL, 1.0, self.pal.line);
        }
        if able {
            self.glow(r, SMALL, &act);
        }
        self.face(r, icon, label, ink);
        if able {
            self.spot(r, SMALL, act, label);
        }
    }
    /// A button that can be on, such as one of a few choices: tinted when it is.
    pub fn toggle(&mut self, r: Rect, icon: Option<char>, label: &str, act: M::Act, on: bool, able: bool) {
        if !on {
            return self.button(r, icon, label, act, None, able);
        }
        let ink = self.picked(r, SMALL);
        if able {
            self.glow(r, SMALL, &act);
        }
        self.face(r, icon, label, ink);
        if able {
            self.spot(r, SMALL, act, label);
        }
    }
    fn face(&self, r: Rect, icon: Option<char>, label: &str, ink: Color) {
        let mut text = r;
        if let Some(i) = icon {
            text.cut_left(12.0);
            let at = text.cut_left(16.0);
            self.p.icon(i, at, 13.0, ink);
            text.cut_left(8.0);
            self.text(label, text, 13.0, 500, ink, Align::Left);
        } else {
            self.text(label, text, 13.0, 500, ink, Align::Center);
        }
    }
    /// 38×22, at the right middle of `r`.
    pub fn switch(&mut self, r: Rect, on: bool, able: bool, act: M::Act, name: &str) {
        let a = rect(r.right() - SWITCH_W, r.cy() - 11.0, SWITCH_W, 22.0);
        let k = if able { 1.0 } else { 0.45 };
        let (back, knob) = if on {
            (self.pal.accent, self.pal.on_accent)
        } else {
            if self.pal.dark || self.st.look().contrast {
                (self.pal.track, self.pal.dim)
            } else {
                (Color::BLACK.alpha(0.2), Color::WHITE)
            }
        };
        self.p.fill(a, 11.0, back.alpha(back.a * k));
        if self.st.look().contrast {
            self.p.stroke(a, 11.0, 1.0, self.pal.line);
        }
        if able {
            self.glow(a, 11.0, &act);
        }
        self.p.circle(if on { a.right() - 11.0 } else { a.x + 11.0 }, a.cy(), 8.0, knob.alpha(knob.a * k));
        if able {
            self.spot_as(a, 11.0, act, name, Role::Switch(on));
        }
    }
    /// A thin bar at the right of a page that is higher than its place.
    pub fn scrollbar(&self, port: Rect, tall: f32, scroll: f32) {
        if tall > port.h && port.h > 0.0 {
            let thumb_h = (port.h * port.h / tall).max(24.0).min(port.h);
            let max_scroll = (tall - port.h).max(1.0);
            let y = port.y + (scroll / max_scroll).clamp(0.0, 1.0) * (port.h - thumb_h);
            self.p.fill(rect(port.right() - 3.0, y, 3.0, thumb_h), 1.5, self.pal.faint);
        }
    }
}
