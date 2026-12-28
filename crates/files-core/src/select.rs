//! Which rows are selected. Rows are positions in the view, but what is remembered is names, so a selection stays on the same files
//! through sorting and reading the folder again. Every call is given the names as the view shows them now. The names must be unique:
//! a view where they are not, such as the Recycle Bin, passes something that is, such as each item's path.
use crate::fold::fold;
use std::collections::HashSet;

/// The keys held during a click or a move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
}

/// Letters typed closer together than this belong to one word.
const TYPING_MS: u64 = 1000;

#[derive(Clone, Debug, Default)]
pub struct Selection {
    names: HashSet<String>,
    focus: Option<String>,
    /// Where a shift range starts.
    anchor: Option<String>,
    typed: String,
    typed_at: u64,
}

fn row_of<S: AsRef<str>>(rows: &[S], name: Option<&str>) -> Option<usize> {
    let name = name?;
    rows.iter().position(|n| n.as_ref() == name)
}

impl Selection {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn is_selected(&self, name: &str) -> bool {
        self.names.contains(name)
    }
    pub fn len(&self) -> usize {
        self.names.len()
    }
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
    /// The item with the keyboard focus, selected or not.
    pub fn focused(&self) -> Option<&str> {
        self.focus.as_deref()
    }
    pub fn focused_row<S: AsRef<str>>(&self, rows: &[S]) -> Option<usize> {
        row_of(rows, self.focused())
    }
    pub fn selected_rows<S: AsRef<str>>(&self, rows: &[S]) -> Vec<usize> {
        rows.iter().enumerate().filter(|(_, n)| self.is_selected(n.as_ref())).map(|(i, _)| i).collect()
    }
    /// A click on empty space: nothing stays selected, the focus stays.
    pub fn clear(&mut self) {
        self.names.clear();
    }
    /// Selects one name and focuses it, for a file that was just made or the folder that was left.
    pub fn only(&mut self, name: &str) {
        self.names.clear();
        self.names.insert(name.to_string());
        self.focus = Some(name.to_string());
        self.anchor = self.focus.clone();
    }

    /// Adds the rows from the anchor to `row`. Without an anchor the range is the row alone.
    fn add_range<S: AsRef<str>>(&mut self, rows: &[S], row: usize) {
        let from = row_of(rows, self.anchor.as_deref()).unwrap_or_else(|| {
            self.anchor = Some(rows[row].as_ref().to_string());
            row
        });
        self.names.extend(rows[from.min(row)..=from.max(row)].iter().map(|n| n.as_ref().to_string()));
    }

    /// A click on a row, plain or with ctrl, shift or both. A row that is not there is ignored.
    pub fn click<S: AsRef<str>>(&mut self, rows: &[S], row: usize, mods: Mods) {
        let Some(name) = rows.get(row).map(|n| n.as_ref()) else { return };
        match (mods.ctrl, mods.shift) {
            (false, false) => return self.only(name),
            (true, false) => {
                if !self.names.remove(name) {
                    self.names.insert(name.to_string());
                }
                self.anchor = Some(name.to_string());
            }
            (ctrl, true) => {
                if !ctrl {
                    self.names.clear();
                }
                self.add_range(rows, row);
            }
        }
        self.focus = Some(name.to_string());
    }

    /// The keyboard going to a row (arrows, Home, End, Page Up). Plain selects it, shift takes the range, ctrl only moves the focus,
    /// and ctrl with shift adds the range. A row past the end means the last one.
    pub fn move_to<S: AsRef<str>>(&mut self, rows: &[S], row: usize, mods: Mods) {
        let Some(last) = rows.len().checked_sub(1) else { return };
        let row = row.min(last);
        if mods.ctrl && !mods.shift {
            self.focus = Some(rows[row].as_ref().to_string());
        } else {
            self.click(rows, row, mods);
        }
    }
    /// `move_to` by a number of rows from the focus. With no focus it starts at the first row, or at the last going backwards.
    pub fn move_by<S: AsRef<str>>(&mut self, rows: &[S], by: isize, mods: Mods) {
        let row = match self.focused_row(rows) {
            Some(at) => at.saturating_add_signed(by),
            None if by < 0 => usize::MAX,
            None => 0,
        };
        self.move_to(rows, row, mods);
    }
    /// Ctrl+Space: the focused item in or out.
    pub fn toggle_focused(&mut self) {
        let Some(name) = self.focus.clone() else { return };
        if !self.names.remove(&name) {
            self.names.insert(name.clone());
        }
        self.anchor = Some(name);
    }

    pub fn select_all<S: AsRef<str>>(&mut self, rows: &[S]) {
        self.names = rows.iter().map(|n| n.as_ref().to_string()).collect();
    }
    pub fn invert<S: AsRef<str>>(&mut self, rows: &[S]) {
        self.names = rows.iter().map(|n| n.as_ref()).filter(|n| !self.names.contains(*n)).map(str::to_string).collect();
    }

    /// What was selected when a rectangle started to be dragged with ctrl or shift. Without them the base is empty.
    pub fn snapshot(&self) -> HashSet<String> {
        self.names.clone()
    }
    /// The rows under a dragged rectangle on top of the base. With `toggle` (ctrl) rows that were in the base leave it.
    /// Call it again with the same base each time the rectangle changes.
    pub fn set_range<S: AsRef<str>>(&mut self, rows: &[S], under: impl IntoIterator<Item = usize>, base: &HashSet<String>, toggle: bool) {
        self.names = base.clone();
        let mut first = None;
        for name in under.into_iter().filter_map(|i| rows.get(i)).map(|n| n.as_ref()) {
            first.get_or_insert(name);
            if !(toggle && base.contains(name)) {
                self.names.insert(name.to_string());
            } else {
                self.names.remove(name);
            }
        }
        if let Some(name) = first {
            self.focus = Some(name.to_string());
            self.anchor = self.focus.clone();
        }
    }

    /// Forgets what is no longer there, after the folder is read again.
    pub fn retain<S: AsRef<str>>(&mut self, rows: &[S]) {
        let here: HashSet<&str> = rows.iter().map(|n| n.as_ref()).collect();
        self.names.retain(|n| here.contains(n.as_str()));
        self.focus = self.focus.take().filter(|n| here.contains(n.as_str()));
        self.anchor = self.anchor.take().filter(|n| here.contains(n.as_str()));
    }
    /// Follows a file that was renamed.
    pub fn rename(&mut self, old: &str, new: &str) {
        if self.names.remove(old) {
            self.names.insert(new.to_string());
        }
        for held in [&mut self.focus, &mut self.anchor] {
            if held.as_deref() == Some(old) {
                *held = Some(new.to_string());
            }
        }
    }

    /// A typed character: selects the next row whose name starts with what has been typed, ignoring case and accents, and returns it.
    /// One letter typed again and again walks through the names that start with it. `now_ms` is any clock in milliseconds.
    pub fn type_ahead<S: AsRef<str>>(&mut self, rows: &[S], typed: char, now_ms: u64) -> Option<usize> {
        if now_ms.saturating_sub(self.typed_at) > TYPING_MS {
            self.typed.clear();
        }
        self.typed_at = now_ms;
        self.typed.push_str(&fold(&typed.to_string()));
        let first = self.typed.chars().next()?;
        let repeated = self.typed.chars().all(|c| c == first);
        let wanted = if repeated { &self.typed[..first.len_utf8()] } else { &self.typed[..] };
        // A new letter looks past the focused row; a longer word may stay on it.
        let start = self.focused_row(rows).map_or(0, |at| at + repeated as usize);
        let found = (0..rows.len()).map(|i| (start + i) % rows.len()).find(|&i| fold(rows[i].as_ref()).starts_with(wanted))?;
        self.only(rows[found].as_ref());
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: [&str; 5] = ["a", "b", "c", "d", "e"];
    const NONE: Mods = Mods { ctrl: false, shift: false };
    const CTRL: Mods = Mods { ctrl: true, shift: false };
    const SHIFT: Mods = Mods { ctrl: false, shift: true };
    const BOTH: Mods = Mods { ctrl: true, shift: true };

    fn at(s: &Selection) -> Vec<usize> {
        s.selected_rows(&ROWS)
    }

    #[test]
    fn clicks_select_toggle_and_range_from_the_anchor() {
        let mut s = Selection::new();
        s.click(&ROWS, 1, NONE);
        s.click(&ROWS, 3, SHIFT);
        assert_eq!(at(&s), [1, 2, 3]);
        s.click(&ROWS, 0, SHIFT);
        assert_eq!(at(&s), [0, 1]);
        s.click(&ROWS, 3, CTRL);
        assert_eq!(at(&s), [0, 1, 3]);
        s.click(&ROWS, 4, BOTH);
        assert_eq!(at(&s), [0, 1, 3, 4]);
        s.click(&ROWS, 0, CTRL);
        assert_eq!(at(&s), [1, 3, 4]);
        assert_eq!(s.focused(), Some("a"));
        s.click(&ROWS, 2, NONE);
        assert_eq!(at(&s), [2]);
    }
    #[test]
    fn shift_with_nothing_clicked_before_takes_one_row_and_anchors_there() {
        let mut s = Selection::new();
        s.click(&ROWS, 2, SHIFT);
        assert_eq!(at(&s), [2]);
        s.click(&ROWS, 4, SHIFT);
        assert_eq!(at(&s), [2, 3, 4]);
    }
    #[test]
    fn selection_stays_on_the_names_when_the_rows_move() {
        let mut s = Selection::new();
        s.click(&ROWS, 0, NONE);
        s.click(&ROWS, 1, CTRL);
        let turned = ["e", "d", "c", "b", "a"];
        assert_eq!(s.selected_rows(&turned), [3, 4]);
        s.click(&turned, 1, SHIFT);
        assert_eq!(s.selected_rows(&turned), [1, 2, 3]);
    }
    #[test]
    fn keys_move_the_focus_and_the_selection() {
        let mut s = Selection::new();
        s.move_by(&ROWS, 1, NONE);
        assert_eq!((at(&s), s.focused()), (vec![0], Some("a")));
        s.move_by(&ROWS, 2, SHIFT);
        assert_eq!(at(&s), [0, 1, 2]);
        s.move_by(&ROWS, 2, CTRL);
        assert_eq!((at(&s), s.focused()), (vec![0, 1, 2], Some("e")));
        s.toggle_focused();
        assert_eq!(at(&s), [0, 1, 2, 4]);
        s.move_by(&ROWS, 100, NONE);
        assert_eq!(at(&s), [4]);
        s.move_by(&ROWS, -100, NONE);
        assert_eq!(at(&s), [0]);
        s.move_to(&ROWS, 3, BOTH);
        assert_eq!(at(&s), [0, 1, 2, 3]);
        let mut fresh = Selection::new();
        fresh.move_by(&ROWS, -1, NONE);
        assert_eq!(at(&fresh), [4]);
    }
    #[test]
    fn an_empty_folder_and_a_row_that_is_not_there_do_nothing() {
        let rows: [&str; 0] = [];
        let mut s = Selection::new();
        s.click(&rows, 0, SHIFT);
        s.move_by(&rows, 1, NONE);
        s.select_all(&rows);
        s.invert(&rows);
        s.toggle_focused();
        assert_eq!(s.type_ahead(&rows, 'a', 0), None);
        s.click(&ROWS, 9, NONE);
        assert!(s.is_empty() && s.focused().is_none());
    }
    #[test]
    fn all_and_invert() {
        let mut s = Selection::new();
        s.click(&ROWS, 1, NONE);
        s.invert(&ROWS);
        assert_eq!(at(&s), [0, 2, 3, 4]);
        s.select_all(&ROWS);
        assert_eq!(s.len(), 5);
        s.invert(&ROWS);
        assert!(s.is_empty());
    }
    #[test]
    fn a_rectangle_adds_to_or_toggles_the_base() {
        let mut s = Selection::new();
        s.click(&ROWS, 0, NONE);
        s.click(&ROWS, 1, CTRL);
        let base = s.snapshot();
        s.set_range(&ROWS, [1, 2, 3], &base, false);
        assert_eq!(at(&s), [0, 1, 2, 3]);
        s.set_range(&ROWS, [1, 2], &base, true);
        assert_eq!(at(&s), [0, 2]);
        s.set_range(&ROWS, [], &base, true);
        assert_eq!(at(&s), [0, 1]);
        s.set_range(&ROWS, [4, 99], &HashSet::new(), false);
        assert_eq!(at(&s), [4]);
    }
    #[test]
    fn what_is_gone_is_forgotten_and_a_rename_is_followed() {
        let mut s = Selection::new();
        s.select_all(&ROWS);
        s.click(&ROWS, 2, CTRL);
        s.click(&ROWS, 2, CTRL);
        s.retain(&["a", "b"]);
        assert_eq!((s.len(), s.focused()), (2, None));
        s.click(&ROWS, 1, NONE);
        s.rename("b", "z");
        assert_eq!((s.is_selected("z"), s.is_selected("b"), s.focused()), (true, false, Some("z")));
    }
    #[test]
    fn typing_jumps_to_the_name_and_starts_over_after_a_second() {
        let rows = ["apple", "Ảnh", "anh 2", "banana", "bob"];
        let mut s = Selection::new();
        assert_eq!(s.type_ahead(&rows, 'a', 5000), Some(0));
        assert_eq!(s.type_ahead(&rows, 'n', 5500), Some(1));
        assert_eq!(s.type_ahead(&rows, 'h', 6500), Some(1));
        assert_eq!(s.type_ahead(&rows, 'b', 7501), Some(3));
        assert_eq!(s.type_ahead(&rows, 'o', 7600), Some(4));
        assert_eq!(s.type_ahead(&rows, 'x', 7700), None);
        assert_eq!(s.focused(), Some("bob"));
    }
    #[test]
    fn one_letter_again_walks_and_wraps() {
        let rows = ["apple", "Ảnh", "banana"];
        let mut s = Selection::new();
        let walked: Vec<_> = (0..4).map(|i| s.type_ahead(&rows, 'A', 100 * i)).collect();
        assert_eq!(walked, [Some(0), Some(1), Some(0), Some(1)]);
    }
}
