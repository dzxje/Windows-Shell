//! What views draw with. A view paints itself and in the same pass writes down what can be clicked.
use crate::look::Look;
use smooth_compose::{Align, Painter, TextStyle};
use smooth_shapes::color::{Color, Palette};
use smooth_shapes::{rect, Rect};
use std::fmt::Debug;

pub const RADIUS: f32 = 16.0;
pub const SMALL: f32 = 10.0;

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
    pub fn card(&self, r: Rect) {
        self.p.fill(r, RADIUS, self.pal.card);
        if self.st.look().contrast {
            self.p.stroke(r, RADIUS, 1.0, self.pal.line);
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
        (self.p.measure(label, 13.0, 600) + if icon { 52.0 } else { 32.0 }).ceil()
    }
    /// `strong` is the one thing to do. Without `able` it is only a picture of a button.
    #[allow(clippy::too_many_arguments)]
    pub fn button(&mut self, r: Rect, icon: Option<char>, label: &str, act: M::Act, strong: Option<Color>, able: bool) {
        let contrast = self.st.look().contrast;
        let ink = match (able, strong) {
            (false, _) => self.pal.faint,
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
        self.p.fill(r, SMALL, strong.filter(|_| able).unwrap_or(self.pal.track));
        if contrast {
            self.p.stroke(r, SMALL, 1.0, self.pal.line);
        }
        if able {
            self.glow(r, SMALL, &act);
        }
        let mut text = r;
        if let Some(i) = icon {
            text.cut_left(12.0);
            let at = text.cut_left(16.0);
            self.p.icon(i, at, 15.0, ink);
            text.cut_left(8.0);
            self.text(label, text, 13.0, 600, ink, Align::Left);
        } else {
            self.text(label, text, 13.0, 600, ink, Align::Center);
        }
        if able {
            self.spot(r, SMALL, act, label);
        }
    }
    /// 40×22, at the right middle of `r`.
    pub fn switch(&mut self, r: Rect, on: bool, able: bool, act: M::Act, name: &str) {
        let a = rect(r.right() - 40.0, r.cy() - 11.0, 40.0, 22.0);
        let k = if able { 1.0 } else { 0.45 };
        let (back, knob) = if on { (self.pal.accent, self.pal.on_accent) } else { (self.pal.track, self.pal.dim) };
        self.p.fill(a, 11.0, back.alpha(back.a * k));
        if self.st.look().contrast {
            self.p.stroke(a, 11.0, 1.0, self.pal.line);
        }
        if able {
            self.glow(a, 11.0, &act);
        }
        self.p.circle(if on { a.right() - 11.0 } else { a.x + 11.0 }, a.cy(), 7.0, knob.alpha(knob.a * k));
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
