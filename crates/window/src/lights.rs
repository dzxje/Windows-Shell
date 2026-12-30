//! The three round buttons at the right of a title bar: minimise, zoom, close. They look as on a Mac and are where Windows
//! has them, as far apart as those that `buttons.exe` lays over other programs. The geometry needs no screen; the drawing is
//! shared by every window.
use smooth_shapes::{rect, Rect};

pub const DIAMETER: f32 = 13.0;
/// From the right edge of the window to the middle of the last button.
const LAST: f32 = 22.0;
/// From one middle to the next.
const STEP: f32 = 21.0;
/// How far below its middle a button still takes the click.
const BELOW: f32 = 14.0;
/// How much of the title bar the click areas take up.
pub const WIDTH: f32 = LAST + 2.0 * STEP + STEP / 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Minimise,
    Zoom,
    Close,
}

/// From left to right.
pub const ALL: [Light; 3] = [Light::Minimise, Light::Zoom, Light::Close];

impl Light {
    /// In a window this wide.
    pub fn center_x(self, w: f32) -> f32 {
        w - LAST - STEP * (2 - self as u8) as f32
    }
}

/// The click area of a button in a window `w` wide, with the middle of its title row at `cy`. They touch, so nothing between two of
/// them moves the window, and reach the edge: in a maximised window the corner of the screen closes it.
pub fn hit_rect(light: Light, w: f32, cy: f32) -> Rect {
    let x = light.center_x(w) - STEP / 2.0;
    let right = if light == Light::Close { w } else { x + STEP };
    rect(x, 0.0, right - x, cy + BELOW)
}

/// Which button is at a point.
pub fn at(x: f32, y: f32, w: f32, cy: f32) -> Option<Light> {
    ALL.into_iter().find(|&l| hit_rect(l, w, cy).contains(x, y))
}

/// For the ring of the keyboard: the square around the round button, if `spot` is the click area of one.
pub fn ring_of(spot: Rect, w: f32) -> Option<Rect> {
    let cy = spot.bottom() - BELOW;
    let light = ALL.into_iter().find(|&l| hit_rect(l, w, cy) == spot)?;
    Some(rect(light.center_x(w) - DIAMETER / 2.0, cy - DIAMETER / 2.0, DIAMETER, DIAMETER))
}

/// The two triangles of the zoom button, from its middle. They point outwards, and at each other when maximised.
pub fn zoom_marks(maximized: bool) -> [[(f32, f32); 3]; 2] {
    let one = if maximized { [(-0.4, -0.4), (-4.6, -0.4), (-0.4, -4.6)] } else { [(-3.2, -3.2), (1.7, -3.2), (-3.2, 1.7)] };
    [one, one.map(|(x, y)| (-x, -y))]
}

/// How the three are to be drawn.
#[cfg(windows)]
pub struct Look {
    /// The pointer is over one of them: all show their symbols.
    pub over: bool,
    /// The window is in front. Behind, they are grey until the pointer comes.
    pub active: bool,
    /// High contrast: outlines and symbols in the colour of the text.
    pub contrast: bool,
    pub down: Option<Light>,
    pub maximized: bool,
    pub grey: smooth_shapes::color::Color,
    pub text: smooth_shapes::color::Color,
}

/// The buttons of a window that is not in front: quiet, but still to be seen on the glass.
#[cfg(windows)]
pub fn grey(pal: &smooth_shapes::color::Palette) -> smooth_shapes::color::Color {
    pal.text.alpha(if pal.dark { 0.24 } else { 0.18 })
}

#[cfg(windows)]
pub fn draw(p: &smooth_compose::Painter, cy: f32, look: &Look) {
    use smooth_shapes::color::{rgb, Color};
    let (r, w) = (DIAMETER / 2.0, p.area().right());
    // One pixel of the screen, but never so thin that it fades away.
    let hair = (1.0 / p.scale).clamp(0.5, 1.0);
    for light in ALL {
        let x = light.center_x(w);
        let around = rect(x - r, cy - r, DIAMETER, DIAMETER);
        let (mut fill, mut ink) = match light {
            Light::Close => (rgb(0xff5f57), rgb(0x6e0a04)),
            Light::Minimise => (rgb(0xfebc2e), rgb(0x7a4a00)),
            Light::Zoom => (rgb(0x28c840), rgb(0x065208)),
        };
        if look.contrast {
            if look.down == Some(light) {
                p.circle(x, cy, r, look.text.alpha(0.3));
            }
            p.stroke(around, r, 1.0, look.text);
            ink = look.text;
        } else {
            if !look.active && !look.over {
                fill = look.grey;
            }
            p.circle(x, cy, r, fill);
            if look.down == Some(light) {
                p.circle(x, cy, r, Color::BLACK.alpha(0.2));
            }
            p.stroke(around, r, hair, Color::BLACK.alpha(0.12));
        }
        if !(look.over || look.contrast) {
            continue;
        }
        match light {
            Light::Close => {
                let d = 2.6;
                p.line((x - d, cy - d), (x + d, cy + d), 1.3, ink);
                p.line((x - d, cy + d), (x + d, cy - d), 1.3, ink);
            }
            Light::Minimise => p.line((x - 3.2, cy), (x + 3.2, cy), 1.4, ink),
            Light::Zoom => {
                for mark in zoom_marks(look.maximized) {
                    p.polygon(&mark.map(|(dx, dy)| (x + dx, cy + dy)), ink);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_click_areas_touch_and_reach_the_corner() {
        const W: f32 = 800.0;
        assert_eq!(ALL.map(|l| l.center_x(W)), [736.0, 757.0, 778.0]);
        for l in ALL {
            let r = hit_rect(l, W, 22.0);
            assert!(r.w >= 20.0 && r.h >= 28.0 && r.contains(l.center_x(W), 22.0));
        }
        for pair in ALL.windows(2) {
            assert_eq!(hit_rect(pair[0], W, 22.0).right(), hit_rect(pair[1], W, 22.0).x);
        }
        assert_eq!(hit_rect(Light::Minimise, W, 22.0).x, W - WIDTH);
        assert_eq!(at(799.5, 0.0, W, 22.0), Some(Light::Close));
    }

    #[test]
    fn a_point_finds_its_button() {
        let mut x = 725.5;
        while x < 800.0 {
            assert!(at(x, 28.0, 800.0, 28.0).is_some(), "a gap at {x}");
            x += 0.25;
        }
        assert_eq!(at(746.4, 28.0, 800.0, 28.0), Some(Light::Minimise));
        assert_eq!(at(746.5, 28.0, 800.0, 28.0), Some(Light::Zoom));
        assert_eq!(at(767.5, 28.0, 800.0, 28.0), Some(Light::Close));
        for (x, y) in [(725.4, 28.0), (800.0, 28.0), (778.0, 42.0), (22.0, 28.0), (778.0, -5.0)] {
            assert_eq!(at(x, y, 800.0, 28.0), None, "{x} {y}");
        }
    }

    #[test]
    fn the_ring_is_round_and_only_for_these() {
        for l in ALL {
            assert_eq!(ring_of(hit_rect(l, 800.0, 22.0), 800.0), Some(rect(l.center_x(800.0) - 6.5, 15.5, 13.0, 13.0)));
        }
        assert_eq!(ring_of(rect(100.0, 8.0, 20.0, 28.0), 800.0), None);
        assert_eq!(ring_of(rect(725.5, 8.0, 42.0, 28.0), 800.0), None);
    }

    #[test]
    fn the_zoom_marks_turn_round_and_stay_inside() {
        assert_ne!(zoom_marks(false), zoom_marks(true));
        for (x, y) in [false, true].into_iter().flat_map(zoom_marks).flatten() {
            assert!(x.hypot(y) < DIAMETER / 2.0);
        }
    }
}
