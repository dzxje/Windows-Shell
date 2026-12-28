//! What views draw with. A view paints itself and in the same pass writes down what can be clicked.
use crate::state::{Act, State};
use smooth_compose::{Align, Painter, TextStyle};
use smooth_shapes::color::{Color, Palette};
use smooth_shapes::{rect, Rect};

pub const RADIUS: f32 = 16.0;
pub const SMALL: f32 = 10.0;

/// Something that can be clicked, reached with Tab and read out.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub r: Rect,
    pub radius: f32,
    pub act: Act,
    pub name: String,
}

pub struct Ui<'a, 'b> {
    pub p: &'a mut Painter<'b>,
    pub st: &'a State,
    pub pal: Palette,
    pub spots: Vec<Spot>,
    /// Where the page scrolls, and how high all of it is.
    pub port: Rect,
    pub tall: f32,
    /// Files whose icons are missing.
    pub wanted: Vec<String>,
    clip: Option<Rect>,
}

impl<'a, 'b> Ui<'a, 'b> {
    pub fn new(p: &'a mut Painter<'b>, st: &'a State) -> Self {
        Self { p, st, pal: st.look.pal, spots: vec![], port: Rect::default(), tall: 0.0, wanted: vec![], clip: None }
    }
    /// The text in the language of the window.
    pub fn t<'t>(&self, vi: &'t str, en: &'t str) -> &'t str {
        self.st.t(vi, en)
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color, align: Align) {
        self.p.text(s, r, TextStyle { size, weight, align, color, wrap: false });
    }
    pub fn paragraph(&self, s: &str, r: Rect, size: f32, color: Color) {
        self.p.text(s, r, TextStyle { size, weight: 400, align: Align::Left, color, wrap: true });
    }
    pub fn hovers(&self, act: &Act) -> bool {
        self.st.hover.as_ref() == Some(act)
    }
    pub fn spot(&mut self, r: Rect, radius: f32, act: Act, name: &str) {
        let r = match self.clip {
            Some(c) => {
                let (x, y) = (r.x.max(c.x), r.y.max(c.y));
                rect(x, y, r.right().min(c.right()) - x, r.bottom().min(c.bottom()) - y)
            }
            None => r,
        };
        if r.w > 0.0 && r.h > 0.0 {
            self.spots.push(Spot { r, radius, act, name: name.into() });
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
        if self.st.look.contrast {
            self.p.stroke(r, RADIUS, 1.0, self.pal.line);
        }
    }
    /// The shade under something the pointer is on or that is held down.
    pub fn glow(&self, r: Rect, radius: f32, act: &Act) {
        if self.hovers(act) {
            self.p.fill(r, radius, self.pal.glow);
            if self.st.down.as_ref() == Some(act) {
                self.p.fill(r, radius, self.pal.glow);
            }
        }
    }
    pub fn button_width(&self, label: &str, icon: bool) -> f32 {
        (self.p.measure(label, 13.0, 600) + if icon { 52.0 } else { 32.0 }).ceil()
    }
    /// `strong` is the one thing to do. Without `able` it is only a picture of a button.
    #[allow(clippy::too_many_arguments)]
    pub fn button(&mut self, r: Rect, icon: Option<char>, label: &str, act: Act, strong: Option<Color>, able: bool) {
        let ink = match (able, strong) {
            (false, _) => self.pal.faint,
            (true, Some(c)) if c == self.pal.accent => self.pal.on_accent,
            (true, Some(_)) => {
                if self.pal.dark && !self.st.look.contrast {
                    smooth_shapes::color::rgb(0x101014)
                } else {
                    self.pal.solid
                }
            }
            (true, None) => self.pal.text,
        };
        self.p.fill(r, SMALL, strong.filter(|_| able).unwrap_or(self.pal.track));
        if self.st.look.contrast {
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
    pub fn switch(&mut self, r: Rect, on: bool, able: bool, act: Act, name: &str) {
        let a = rect(r.right() - 40.0, r.cy() - 11.0, 40.0, 22.0);
        let k = if able { 1.0 } else { 0.45 };
        let (back, knob) = if on { (self.pal.accent, self.pal.on_accent) } else { (self.pal.track, self.pal.dim) };
        self.p.fill(a, 11.0, back.alpha(back.a * k));
        if self.st.look.contrast {
            self.p.stroke(a, 11.0, 1.0, self.pal.line);
        }
        if able {
            self.glow(a, 11.0, &act);
        }
        self.p.circle(if on { a.right() - 11.0 } else { a.x + 11.0 }, a.cy(), 7.0, knob.alpha(knob.a * k));
        if able {
            self.spot(a, 11.0, act, name);
        }
    }
}
