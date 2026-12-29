//! How a picture lies on a screen.

/// As Windows numbers them (`DESKTOP_WALLPAPER_POSITION`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Centre,
    Tile,
    Stretch,
    /// All of it is seen.
    Whole,
    /// Nothing of the screen stays free.
    Fill,
    /// One picture over all screens.
    Span,
}
impl Fit {
    pub fn of(n: i32) -> Fit {
        [Fit::Centre, Fit::Tile, Fit::Stretch, Fit::Whole, Fit::Fill, Fit::Span].get(n as usize).copied().unwrap_or(Fit::Fill)
    }
}

/// The size a picture is brought to, and where its corner then is on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lie {
    pub w: u32,
    pub h: u32,
    pub x: i32,
    pub y: i32,
}

/// `screen` is where the screen is on the desktop (x, y, w, h), and `all` the same for all of them together.
pub fn lie(fit: Fit, picture: (u32, u32), screen: (i32, i32, i32, i32), all: (i32, i32, i32, i32)) -> Lie {
    let (pw, ph) = (picture.0.max(1) as f64, picture.1.max(1) as f64);
    let on = |(w, h): (i32, i32), cover: bool| {
        let (a, b) = (w as f64 / pw, h as f64 / ph);
        let k = if cover { a.max(b) } else { a.min(b) };
        // Never a pixel too small because of rounding.
        let (nw, nh) = ((pw * k - 1e-6).ceil().max(1.0) as i32, (ph * k - 1e-6).ceil().max(1.0) as i32);
        Lie { w: nw as u32, h: nh as u32, x: (w - nw) / 2, y: (h - nh) / 2 }
    };
    let (sw, sh) = (screen.2, screen.3);
    match fit {
        Fit::Centre => Lie { w: picture.0, h: picture.1, x: (sw - picture.0 as i32) / 2, y: (sh - picture.1 as i32) / 2 },
        Fit::Tile => Lie { w: picture.0, h: picture.1, x: 0, y: 0 },
        Fit::Stretch => Lie { w: sw.max(1) as u32, h: sh.max(1) as u32, x: 0, y: 0 },
        Fit::Whole => on((sw, sh), false),
        Fit::Fill => on((sw, sh), true),
        Fit::Span => {
            let l = on((all.2, all.3), true);
            Lie { x: l.x + all.0 - screen.0, y: l.y + all.1 - screen.1, ..l }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: (i32, i32, i32, i32) = (0, 0, 1920, 1080);
    const B: (i32, i32, i32, i32) = (-1920, 0, 1920, 1200);
    const ALL: (i32, i32, i32, i32) = (-1920, 0, 3840, 1200);
    #[test]
    fn filled_and_whole() {
        assert_eq!(lie(Fit::Fill, (3840, 2400), B, ALL), Lie { w: 1920, h: 1200, x: 0, y: 0 });
        assert_eq!(lie(Fit::Fill, (3840, 2400), A, ALL), Lie { w: 1920, h: 1200, x: 0, y: -60 });
        assert_eq!(lie(Fit::Whole, (1000, 1000), A, ALL), Lie { w: 1080, h: 1080, x: 420, y: 0 });
        assert_eq!(lie(Fit::Stretch, (10, 1000), A, ALL), Lie { w: 1920, h: 1080, x: 0, y: 0 });
        assert_eq!(lie(Fit::Centre, (100, 100), A, ALL), Lie { w: 100, h: 100, x: 910, y: 490 });
    }
    #[test]
    fn one_picture_over_all_screens() {
        let (l, r) = (lie(Fit::Span, (3840, 1200), B, ALL), lie(Fit::Span, (3840, 1200), A, ALL));
        assert_eq!((l.x, r.x), (0, -1920));
        assert_eq!((l.w, l.h), (3840, 1200));
    }
    #[test]
    fn nothing_breaks_a_strange_picture() {
        assert_eq!(lie(Fit::Fill, (0, 0), A, ALL).w, 1920);
        assert_eq!(Fit::of(4), Fit::Fill);
        assert_eq!(Fit::of(-7), Fit::Fill);
    }
}
