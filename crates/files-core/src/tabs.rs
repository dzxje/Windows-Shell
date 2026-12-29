//! The tabs of a window, each with its own way back and forward. There is always at least one.
use crate::{
    path::{self, Place},
    sort::Order,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    List,
    Grid,
}

/// A place left behind, and how it looked when it was left.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub place: Place,
    pub scroll: f32,
    pub focus: Option<String>,
}

const HISTORY: usize = 100;
const REOPEN: usize = 10;

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    place: Place,
    pub order: Order,
    pub view: View,
    /// How far the view is scrolled. The window keeps this up to date so that it can be remembered.
    pub scroll: f32,
    /// The focused name, kept up to date the same way. After going back or up it says what to focus.
    pub focus: Option<String>,
    back: Vec<Step>,
    forward: Vec<Step>,
}

fn keep(steps: &mut Vec<Step>, step: Step, most: usize) {
    steps.push(step);
    if steps.len() > most {
        steps.remove(0);
    }
}

impl Tab {
    pub fn new(place: Place) -> Self {
        Self { place, order: Order::default(), view: View::default(), scroll: 0.0, focus: None, back: Vec::new(), forward: Vec::new() }
    }
    pub fn place(&self) -> &Place {
        &self.place
    }
    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }
    pub fn can_up(&self) -> bool {
        self.place.parent().is_some()
    }
    fn here(&self) -> Step {
        Step { place: self.place.clone(), scroll: self.scroll, focus: self.focus.clone() }
    }
    fn show(&mut self, step: Step) {
        (self.place, self.scroll, self.focus) = (step.place, step.scroll, step.focus);
    }
    /// Opens a place. Going where the tab already is changes nothing and returns false.
    pub fn go(&mut self, place: Place) -> bool {
        if self.place.same(&place) {
            return false;
        }
        let left = self.here();
        keep(&mut self.back, left, HISTORY);
        self.forward.clear();
        self.show(Step { place, scroll: 0.0, focus: None });
        true
    }
    pub fn back(&mut self) -> bool {
        let Some(step) = self.back.pop() else { return false };
        let left = self.here();
        keep(&mut self.forward, left, HISTORY);
        self.show(step);
        true
    }
    pub fn forward(&mut self) -> bool {
        let Some(step) = self.forward.pop() else { return false };
        let left = self.here();
        keep(&mut self.back, left, HISTORY);
        self.show(step);
        true
    }
    /// Goes to the folder above and focuses the one it came from: its name, or `C:` for a drive.
    pub fn up(&mut self) -> bool {
        let Some(parent) = self.place.parent() else { return false };
        let from = match &self.place {
            Place::Dir(p) => Some(path::name(p).to_string()),
            _ => None,
        };
        self.go(parent);
        self.focus = from;
        true
    }
}

/// What closing a tab led to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    Tab,
    /// It was the only tab: the window should close. The tab is still there.
    Window,
    /// There is no such tab.
    Nothing,
}

#[derive(Clone, Debug)]
pub struct Tabs {
    tabs: Vec<Tab>,
    active: usize,
    /// Closed tabs and where they were, newest last.
    closed: Vec<(usize, Tab)>,
}

impl Tabs {
    pub fn new(place: Place) -> Self {
        Self { tabs: vec![Tab::new(place)], active: 0, closed: Vec::new() }
    }
    pub fn all(&self) -> &[Tab] {
        &self.tabs
    }
    /// Never 0.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        self.tabs.len()
    }
    pub fn active_index(&self) -> usize {
        self.active
    }
    pub fn active(&self) -> &Tab {
        &self.tabs[self.active]
    }
    pub fn active_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }
    pub fn can_reopen(&self) -> bool {
        !self.closed.is_empty()
    }
    /// A new tab at the end, looking like the current one. `switch` is false for one opened behind, as by a middle click.
    pub fn open(&mut self, place: Place, switch: bool) -> usize {
        let mut tab = Tab::new(place);
        (tab.order, tab.view) = (self.active().order, self.active().view);
        self.tabs.push(tab);
        if switch {
            self.active = self.tabs.len() - 1;
        }
        self.tabs.len() - 1
    }
    /// A copy with the same history, next to the original, and switched to.
    pub fn duplicate(&mut self, at: usize) -> bool {
        let Some(tab) = self.tabs.get(at).cloned() else { return false };
        self.tabs.insert(at + 1, tab);
        self.active = at + 1;
        true
    }
    /// Closing the current tab moves to the one on its right, or on its left if it was last.
    pub fn close(&mut self, at: usize) -> Closed {
        if at >= self.tabs.len() {
            return Closed::Nothing;
        }
        if self.tabs.len() == 1 {
            return Closed::Window;
        }
        let tab = self.tabs.remove(at);
        self.closed.push((at, tab));
        if self.closed.len() > REOPEN {
            self.closed.remove(0);
        }
        if at < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.tabs.len() - 1);
        Closed::Tab
    }
    /// Brings back the tab closed last, where it was, and switches to it.
    pub fn reopen(&mut self) -> bool {
        let Some((at, tab)) = self.closed.pop() else { return false };
        let at = at.min(self.tabs.len());
        self.tabs.insert(at, tab);
        self.active = at;
        true
    }
    /// Drags a tab to another position. The current tab stays current.
    pub fn move_tab(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tabs.len() || to >= self.tabs.len() {
            return false;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active = if self.active == from {
            to
        } else {
            let after_removal = self.active - (self.active > from) as usize;
            after_removal + (after_removal >= to) as usize
        };
        true
    }
    pub fn switch(&mut self, to: usize) -> bool {
        let ok = to < self.tabs.len();
        if ok {
            self.active = to;
        }
        ok
    }
    /// Ctrl+Tab and Ctrl+Shift+Tab: round and round.
    pub fn cycle(&mut self, backwards: bool) {
        let n = self.tabs.len();
        self.active = (self.active + if backwards { n - 1 } else { 1 }) % n;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(p: &str) -> Place {
        Place::Dir(p.into())
    }
    fn places(t: &Tabs) -> Vec<String> {
        t.all().iter().map(|t| t.place().label(crate::text::Lang::En)).collect()
    }
    fn three() -> Tabs {
        let mut t = Tabs::new(dir(r"C:\a"));
        t.open(dir(r"C:\b"), true);
        t.open(dir(r"C:\c"), true);
        t
    }

    #[test]
    fn back_and_forward_bring_scroll_and_focus() {
        let mut t = Tab::new(dir(r"C:\a"));
        assert!(!t.back() && !t.forward());
        (t.scroll, t.focus) = (40.0, Some("x".into()));
        assert!(t.go(dir(r"C:\a\x")));
        assert_eq!((t.scroll, t.focus.clone()), (0.0, None));
        t.scroll = 7.0;
        assert!(t.back());
        assert_eq!((t.place(), t.scroll, t.focus.as_deref()), (&dir(r"C:\a"), 40.0, Some("x")));
        assert!(t.forward());
        assert_eq!((t.place(), t.scroll), (&dir(r"C:\a\x"), 7.0));
    }
    #[test]
    fn going_somewhere_new_drops_the_way_forward_and_staying_adds_nothing() {
        let mut t = Tab::new(Place::Drives);
        t.go(dir(r"C:\"));
        assert!(!t.go(dir(r"c:\")));
        t.back();
        assert!(t.can_forward());
        t.go(Place::Bin);
        assert!(!t.can_forward() && t.can_back());
    }
    #[test]
    fn up_focuses_where_it_came_from() {
        let mut t = Tab::new(dir(r"C:\a\b"));
        assert!(t.up());
        assert_eq!((t.place(), t.focus.as_deref()), (&dir(r"C:\a"), Some("b")));
        t.up();
        t.up();
        assert_eq!((t.place(), t.focus.as_deref()), (&Place::Drives, Some("C:")));
        assert!(!t.up() && !t.can_up());
        t.back();
        assert_eq!(t.place(), &dir(r"C:\"));
    }
    #[test]
    fn history_has_a_limit() {
        let mut t = Tab::new(Place::Drives);
        for i in 0..500 {
            t.go(dir(&format!(r"C:\{i}")));
        }
        assert_eq!(std::iter::from_fn(|| t.back().then_some(())).count(), HISTORY);
    }
    #[test]
    fn closing_picks_the_neighbour_and_the_last_closes_the_window() {
        let mut t = three();
        t.switch(1);
        assert_eq!(t.close(1), Closed::Tab);
        assert_eq!((places(&t), t.active_index()), (vec!["a".into(), "c".into()], 1));
        assert_eq!(t.close(1), Closed::Tab);
        assert_eq!(t.active_index(), 0);
        assert_eq!(t.close(0), Closed::Window);
        assert_eq!(t.close(5), Closed::Nothing);
        assert_eq!(t.len(), 1);
    }
    #[test]
    fn closing_a_tab_on_the_left_keeps_the_current_one() {
        let mut t = three();
        t.close(0);
        assert_eq!(t.active().place(), &dir(r"C:\c"));
    }
    #[test]
    fn reopen_brings_back_the_last_ten_where_they_were() {
        let mut t = three();
        t.close(1);
        assert!(t.reopen());
        assert_eq!((places(&t), t.active_index()), (vec!["a".into(), "b".into(), "c".into()], 1));
        assert!(!t.reopen());
        for i in 0..15 {
            t.open(dir(&format!(r"C:\{i}")), true);
        }
        while t.close(t.len() - 1) == Closed::Tab {}
        assert_eq!(std::iter::from_fn(|| t.reopen().then_some(())).count(), REOPEN);
    }
    #[test]
    fn moving_a_tab_keeps_the_same_one_current() {
        for from in 0..3 {
            for to in 0..3 {
                for active in 0..3 {
                    let mut t = three();
                    t.switch(active);
                    let was = t.active().place().clone();
                    assert!(t.move_tab(from, to));
                    assert_eq!(t.active().place(), &was, "{from} {to} {active}");
                }
            }
        }
        assert!(!three().move_tab(0, 3));
    }
    #[test]
    fn open_duplicate_and_cycle() {
        let mut t = Tabs::new(Place::Drives);
        t.active_mut().view = View::Grid;
        assert_eq!(t.open(Place::Bin, false), 1);
        assert_eq!((t.active_index(), t.all()[1].view), (0, View::Grid));
        t.active_mut().go(dir(r"C:\"));
        assert!(t.duplicate(0) && !t.duplicate(9));
        assert_eq!((t.len(), t.active_index(), t.active().can_back()), (3, 1, true));
        t.cycle(false);
        t.cycle(false);
        assert_eq!(t.active_index(), 0);
        t.cycle(true);
        assert_eq!(t.active_index(), 2);
        assert!(!t.switch(3));
    }
}
