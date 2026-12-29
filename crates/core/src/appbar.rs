//! The bars that programs dock to the edges of the screens, and what is left for windows. Explorer keeps this list as long as it is
//! the shell; without it we do. Everything is in pixels of the whole desktop.

/// Left, top, right, bottom.
pub type Area = [i32; 4];
/// The edges as programs name them.
pub const LEFT: u32 = 0;
pub const TOP: u32 = 1;
pub const RIGHT: u32 = 2;
pub const BOTTOM: u32 = 3;

struct Bar {
    window: isize,
    /// The message it wants its news with.
    message: u32,
    /// Where it is, once it has said so.
    place: Option<(u32, Area)>,
}
/// One that slides out of view. There is one for an edge of a screen at most.
struct Hiding {
    window: isize,
    edge: u32,
    screen: Area,
}
#[derive(Default)]
pub struct Bars {
    list: Vec<Bar>,
    hiding: Vec<Hiding>,
}

fn overlap(a: &Area, b: &Area) -> i64 {
    i64::from((a[2].min(b[2]) - a[0].max(b[0])).max(0)) * i64::from((a[3].min(b[3]) - a[1].max(b[1])).max(0))
}
/// The screen that has most of it. The first one, which is the main one, if it is on none.
fn screen_of(area: &Area, screens: &[Area]) -> Option<Area> {
    let first = screens.first()?;
    Some(*screens.iter().rev().max_by_key(|s| overlap(area, s)).filter(|s| overlap(area, s) > 0).unwrap_or(first))
}
/// Takes from an area what a bar at that edge covers.
fn cut(area: &mut Area, edge: u32, bar: &Area) {
    match edge {
        LEFT => area[0] = area[0].max(bar[2]),
        TOP => area[1] = area[1].max(bar[3]),
        RIGHT => area[2] = area[2].min(bar[0]),
        BOTTOM => area[3] = area[3].min(bar[1]),
        _ => {}
    }
}
/// How far it reaches into the screen, and how far it could.
fn depth(edge: u32, bar: &Area, screen: &Area) -> (i32, i32) {
    match edge {
        LEFT => (bar[2] - screen[0], screen[2] - screen[0]),
        TOP => (bar[3] - screen[1], screen[3] - screen[1]),
        RIGHT => (screen[2] - bar[0], screen[2] - screen[0]),
        _ => (screen[3] - bar[1], screen[3] - screen[1]),
    }
}

impl Bars {
    /// `false` if it is known already.
    pub fn add(&mut self, window: isize, message: u32) -> bool {
        let new = window != 0 && self.list.iter().all(|b| b.window != window);
        if new {
            self.list.push(Bar { window, message, place: None });
        }
        new
    }
    /// Whether it had taken a place.
    pub fn remove(&mut self, window: isize) -> bool {
        self.hiding.retain(|h| h.window != window);
        let place = self.list.iter().position(|b| b.window == window).and_then(|i| self.list.remove(i).place);
        place.is_some()
    }
    /// Forgets those whose window is gone. Whether one of them had taken a place.
    pub fn tidy(&mut self, there: impl Fn(isize) -> bool) -> bool {
        let gone: Vec<isize> = self.list.iter().map(|b| b.window).chain(self.hiding.iter().map(|h| h.window)).filter(|w| !there(*w)).collect();
        gone.into_iter().fold(false, |any, w| self.remove(w) | any)
    }
    /// Where a bar may go that wants to be there: inside the screen, and beside those that came before it.
    pub fn ask(&self, window: isize, edge: u32, want: Area, screens: &[Area]) -> Area {
        let Some(mut free) = screen_of(&want, screens) else { return want };
        let screen = free;
        for b in self.list.iter().take_while(|b| b.window != window) {
            if let Some((at, place)) = b.place.filter(|p| screen_of(&p.1, screens) == Some(screen)) {
                cut(&mut free, at, &place);
            }
        }
        let mut got = [want[0].max(free[0]), want[1].max(free[1]), want[2].min(free[2]), want[3].min(free[3])];
        // At its own edge it moves over and keeps its size, as far as there is room.
        let (across, down) = (want[2] - want[0], want[3] - want[1]);
        match edge {
            LEFT => got[2] = (got[0] + across).min(free[2]),
            TOP => got[3] = (got[1] + down).min(free[3]),
            RIGHT => got[0] = (got[2] - across).max(free[0]),
            BOTTOM => got[1] = (got[3] - down).max(free[1]),
            _ => {}
        }
        [got[0], got[1], got[2].max(got[0]), got[3].max(got[1])]
    }
    /// It takes that place, or the one nearest to it that is free. Also says whether that changed anything.
    pub fn set(&mut self, window: isize, edge: u32, want: Area, screens: &[Area]) -> (Area, bool) {
        let got = self.ask(window, edge, want, screens);
        let Some(b) = self.list.iter_mut().find(|b| b.window == window).filter(|_| edge <= BOTTOM) else { return (got, false) };
        let new = b.place != Some((edge, got));
        b.place = Some((edge, got));
        (got, new)
    }
    /// What each screen has left for windows. A bar over more than half of it is taken for a mistake, or nothing could be used any more.
    pub fn work(&self, screens: &[Area]) -> Vec<Area> {
        let mut out = screens.to_vec();
        for (edge, place) in self.list.iter().filter_map(|b| b.place) {
            let Some(i) = screen_of(&place, screens).and_then(|s| screens.iter().position(|o| *o == s)) else { continue };
            let (deep, all) = depth(edge, &place, &screens[i]);
            if deep > 0 && deep * 2 <= all {
                cut(&mut out[i], edge, &place);
            }
        }
        out
    }
    /// Everybody but this one, with the message they want.
    pub fn others(&self, window: isize) -> Vec<(isize, u32)> {
        self.list.iter().filter(|b| b.window != window && b.message != 0).map(|b| (b.window, b.message)).collect()
    }
    /// The one that hides at that edge of a screen, or 0. `at` is anywhere on that screen; without it the main one is meant.
    pub fn hiding(&self, edge: u32, at: Option<Area>, screens: &[Area]) -> isize {
        let screen = at.and_then(|a| screen_of(&a, screens)).or(screens.first().copied());
        self.hiding.iter().find(|h| h.edge == edge && Some(h.screen) == screen).map_or(0, |h| h.window)
    }
    /// Takes that edge for one that hides, or gives it up. `false` if somebody else has it.
    pub fn hide(&mut self, window: isize, edge: u32, at: Option<Area>, on: bool, screens: &[Area]) -> bool {
        let Some(screen) = at.and_then(|a| screen_of(&a, screens)).or(screens.first().copied()) else { return false };
        let there = self.hiding(edge, Some(screen), screens);
        if there != 0 && there != window {
            return false;
        }
        self.hiding.retain(|h| !(h.window == window && h.edge == edge && h.screen == screen));
        if on {
            self.hiding.push(Hiding { window, edge, screen });
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MAIN: Area = [0, 0, 1920, 1080];
    const LEFT_ONE: Area = [-1280, 0, 0, 1024];
    const BOTH: [Area; 2] = [MAIN, LEFT_ONE];

    #[test]
    fn a_strip_makes_room_and_gives_it_back() {
        let mut b = Bars::default();
        assert!(b.add(1, 5) && !b.add(1, 5) && !b.add(0, 5));
        assert_eq!(b.work(&BOTH), BOTH, "nothing is taken before it has a place");
        assert_eq!(b.set(1, BOTTOM, [0, 1020, 1920, 1080], &BOTH), ([0, 1020, 1920, 1080], true));
        assert!(!b.set(1, BOTTOM, [0, 1020, 1920, 1080], &BOTH).1, "the same again is no news");
        assert_eq!(b.work(&BOTH), [[0, 0, 1920, 1020], LEFT_ONE]);
        assert!(b.remove(1) && !b.remove(1));
        assert_eq!(b.work(&BOTH), BOTH);
    }
    #[test]
    fn the_later_one_moves_over() {
        let mut b = Bars::default();
        b.add(1, 5);
        b.add(2, 6);
        b.set(1, BOTTOM, [0, 1020, 1920, 1080], &BOTH);
        // It asks with the whole screen, as many do, and with what it needs.
        assert_eq!(b.ask(2, BOTTOM, MAIN, &BOTH), [0, 0, 1920, 1020]);
        assert_eq!(b.set(2, BOTTOM, [0, 1040, 1920, 1080], &BOTH).0, [0, 980, 1920, 1020]);
        assert_eq!(b.work(&BOTH)[0], [0, 0, 1920, 980]);
        assert_eq!(b.ask(1, BOTTOM, [0, 1020, 1920, 1080], &BOTH), [0, 1020, 1920, 1080], "the first one stays");
        // One at the side ends where the one below begins.
        b.add(3, 0);
        assert_eq!(b.set(3, LEFT, [0, 0, 200, 1080], &BOTH).0, [0, 0, 200, 980]);
        assert_eq!(b.work(&BOTH), [[200, 0, 1920, 980], LEFT_ONE]);
        assert_eq!(b.others(1), [(2, 6)], "the third wants no news");
    }
    #[test]
    fn screens_do_not_mix() {
        let mut b = Bars::default();
        b.add(1, 5);
        b.add(2, 5);
        b.set(1, TOP, [-1280, 0, 0, 40], &BOTH);
        assert_eq!(b.work(&BOTH), [MAIN, [-1280, 40, 0, 1024]]);
        assert_eq!(b.set(2, TOP, [0, 0, 1920, 30], &BOTH).0, [0, 0, 1920, 30]);
        // The screen it was on is gone.
        assert_eq!(b.work(&[MAIN])[0][1], 40);
        assert_eq!(b.work(&[]), [] as [Area; 0]);
    }
    #[test]
    fn mistakes_do_not_take_the_screen() {
        let mut b = Bars::default();
        b.add(1, 5);
        for wrong in [MAIN, [0, 100, 1920, 1080], [0, 0, 0, 0], [5000, 5000, 4000, 4000], [i32::MIN / 4, 0, i32::MAX / 4, 1080]] {
            b.set(1, BOTTOM, wrong, &BOTH);
            assert_eq!(b.work(&BOTH), BOTH, "{wrong:?}");
        }
        assert!(!b.set(1, 9, [0, 0, 10, 10], &BOTH).1);
        assert!(!b.set(7, TOP, [0, 0, 1920, 30], &BOTH).1, "never announced");
        b.set(1, TOP, [0, 0, 1920, 30], &BOTH);
        assert!(!b.tidy(|_| true) && b.tidy(|_| false));
        assert_eq!(b.work(&BOTH), BOTH);
    }
    #[test]
    fn one_hides_at_an_edge() {
        let mut b = Bars::default();
        assert!(b.hide(1, BOTTOM, None, true, &BOTH) && b.hide(1, BOTTOM, None, true, &BOTH));
        assert!(!b.hide(2, BOTTOM, Some(MAIN), true, &BOTH) && !b.hide(2, BOTTOM, None, false, &BOTH));
        assert!(b.hide(2, BOTTOM, Some(LEFT_ONE), true, &BOTH) && b.hide(2, TOP, None, true, &BOTH));
        assert_eq!([b.hiding(BOTTOM, None, &BOTH), b.hiding(BOTTOM, Some(LEFT_ONE), &BOTH), b.hiding(LEFT, None, &BOTH)], [1, 2, 0]);
        assert!(b.hide(1, BOTTOM, None, false, &BOTH));
        assert_eq!(b.hiding(BOTTOM, None, &BOTH), 0);
        b.tidy(|w| w != 2);
        assert_eq!(b.hiding(TOP, None, &BOTH), 0);
    }
}
