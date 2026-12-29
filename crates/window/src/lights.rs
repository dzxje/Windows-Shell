//! The three round buttons at the left of a title bar, as on a Mac: close, minimise, zoom. The geometry needs no screen;
//! the drawing is shared by every window.
use smooth_shapes::{rect, Rect};

pub const DIAMETER: f32 = 12.0;
/// The middle of the first button.
const FIRST: f32 = 22.0;
/// From one middle to the next.
const STEP: f32 = 20.0;
/// What takes the click of one button. They touch, so nothing between two of them moves the window.
const HIT: (f32, f32) = (STEP, 28.0);
/// Where the last click area ends.
pub const END: f32 = FIRST + 2.0 * STEP + STEP / 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Close,
    Minimise,
    Zoom,
}

/// From left to right.
pub const ALL: [Light; 3] = [Light::Close, Light::Minimise, Light::Zoom];

impl Light {
    pub fn center_x(self) -> f32 {
        FIRST + STEP * self as u8 as f32
    }
}

/// The click area of a button in a title row whose middle is at `cy`.
pub fn hit_rect(light: Light, cy: f32) -> Rect {
    rect(light.center_x() - HIT.0 / 2.0, cy - HIT.1 / 2.0, HIT.0, HIT.1)
}

/// Which button is at a point.
pub fn at(x: f32, y: f32, cy: f32) -> Option<Light> {
    ALL.into_iter().find(|&l| hit_rect(l, cy).contains(x, y))
}

/// For the ring of the keyboard: the square around the round button, if `spot` is the click area of one.
pub fn ring_of(spot: Rect) -> Option<Rect> {
    let light = ALL.into_iter().find(|&l| hit_rect(l, spot.cy()) == spot)?;
    Some(rect(light.center_x() - DIAMETER / 2.0, spot.cy() - DIAMETER / 2.0, DIAMETER, DIAMETER))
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
    let r = DIAMETER / 2.0;
    // One pixel of the screen, but never so thin that it fades away.
    let hair = (1.0 / p.scale).clamp(0.5, 1.0);
    for light in ALL {
        let x = light.center_x();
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
    fn the_click_areas_touch_and_are_large_enough() {
        for l in ALL {
            let r = hit_rect(l, 22.0);
            assert!(r.w >= 20.0 && r.h >= 28.0);
            assert_eq!(r.center_point(), (l.center_x(), 22.0));
        }
        assert_eq!(ALL.map(Light::center_x), [22.0, 42.0, 62.0]);
        for pair in ALL.windows(2) {
            assert_eq!(hit_rect(pair[0], 22.0).right(), hit_rect(pair[1], 22.0).x);
        }
        assert_eq!(hit_rect(Light::Zoom, 22.0).right(), END);
    }

    #[test]
    fn a_point_finds_its_button() {
        let mut x = 12.0;
        while x < END {
            assert!(at(x, 28.0, 28.0).is_some(), "a gap at {x}");
            x += 0.25;
        }
        assert_eq!(at(12.0, 28.0, 28.0), Some(Light::Close));
        assert_eq!(at(31.9, 28.0, 28.0), Some(Light::Close));
        assert_eq!(at(32.0, 28.0, 28.0), Some(Light::Minimise));
        assert_eq!(at(52.0, 28.0, 28.0), Some(Light::Zoom));
        for (x, y) in [(11.9, 28.0), (72.0, 28.0), (22.0, 13.9), (22.0, 42.0), (-20.0, 28.0), (22.0, -5.0)] {
            assert_eq!(at(x, y, 28.0), None, "{x} {y}");
        }
    }

    #[test]
    fn the_ring_is_round_and_only_for_these() {
        assert_eq!(ring_of(hit_rect(Light::Minimise, 22.0)), Some(rect(36.0, 16.0, 12.0, 12.0)));
        assert_eq!(ring_of(rect(100.0, 8.0, 20.0, 28.0)), None);
        assert_eq!(ring_of(rect(12.0, 8.0, 40.0, 28.0)), None);
    }

    #[test]
    fn the_zoom_marks_turn_round_and_stay_inside() {
        assert_ne!(zoom_marks(false), zoom_marks(true));
        for (x, y) in [false, true].into_iter().flat_map(zoom_marks).flatten() {
            assert!(x.hypot(y) < DIAMETER / 2.0);
        }
    }
}
