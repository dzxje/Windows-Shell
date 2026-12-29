//! Where the icons are: in columns from the top left, unless somebody moved them.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A place on one of the screens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Cell {
    pub screen: usize,
    pub col: i32,
    pub row: i32,
}

/// The cells of one screen, in pixels of its window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    left: i32,
    top: i32,
    pub w: i32,
    pub h: i32,
    pub cols: i32,
    pub rows: i32,
}

impl Grid {
    /// `work` is what the taskbar leaves free: left, top, right, bottom.
    pub fn new(work: (i32, i32, i32, i32), scale: f32) -> Grid {
        let px = |v: f32| (v * scale).round() as i32;
        let (w, h, gap) = (px(84.0), px(98.0), px(8.0));
        let (l, t, r, b) = work;
        Grid { left: l + gap, top: t + gap, w, h, cols: ((r - l - gap) / w).max(1), rows: ((b - t - gap) / h).max(1) }
    }
    /// Left, top, right, bottom.
    pub fn rect(&self, c: Cell) -> (i32, i32, i32, i32) {
        let (x, y) = (self.left + c.col * self.w, self.top + c.row * self.h);
        (x, y, x + self.w, y + self.h)
    }
    /// The nearest cell to a point.
    pub fn at(&self, screen: usize, x: i32, y: i32) -> Cell {
        Cell { screen, col: ((x - self.left).div_euclid(self.w)).clamp(0, self.cols - 1), row: ((y - self.top).div_euclid(self.h)).clamp(0, self.rows - 1) }
    }
    fn has(&self, c: Cell) -> bool {
        (0..self.cols).contains(&c.col) && (0..self.rows).contains(&c.row)
    }
}

/// The nearest free cell from `from` on, down the columns, then on the other screens. If everything is taken, icons share.
fn free(grids: &[Grid], taken: &BTreeSet<Cell>, from: Cell) -> Cell {
    let order = (from.screen..grids.len()).chain(0..from.screen.min(grids.len()));
    for screen in order {
        let g = &grids[screen];
        let start = if screen == from.screen { from.col * g.rows + from.row } else { 0 };
        let all = g.cols * g.rows;
        for i in (start..all).chain(0..start.min(all)) {
            let c = Cell { screen, col: i / g.rows, row: i % g.rows };
            if !taken.contains(&c) {
                return c;
            }
        }
    }
    from
}

/// Gives every name a cell: the one it had, if there still is one, and else the next free one. `main` is the first screen.
pub fn arrange<'a>(grids: &[Grid], main: usize, names: impl Iterator<Item = &'a str> + Clone, kept: &BTreeMap<String, Cell>) -> BTreeMap<String, Cell> {
    let mut out = BTreeMap::new();
    let mut taken = BTreeSet::new();
    for n in names.clone() {
        if let Some(c) = kept.get(n).filter(|c| grids.get(c.screen).is_some_and(|g| g.has(**c))) {
            if taken.insert(*c) {
                out.insert(n.to_string(), *c);
            }
        }
    }
    for n in names {
        if !out.contains_key(n) {
            let c = free(grids, &taken, Cell { screen: main, col: 0, row: 0 });
            taken.insert(c);
            out.insert(n.to_string(), c);
        }
    }
    out
}

/// Moves some icons by as many cells as the pointer went, to the nearest free ones. The rest stays.
pub fn shift(grids: &[Grid], places: &mut BTreeMap<String, Cell>, moved: &[String], held: Cell, to: Cell) {
    let mut taken: BTreeSet<Cell> = places.iter().filter(|(n, _)| !moved.contains(n)).map(|(_, c)| *c).collect();
    let before: Vec<(String, Cell)> = moved.iter().filter_map(|n| Some((n.clone(), *places.get(n)?))).collect();
    let Some(g) = grids.get(to.screen) else { return };
    for (n, c) in before {
        // Those from another screen gather around the one that was held.
        let (dc, dr) = if c.screen == held.screen { (c.col - held.col, c.row - held.row) } else { (0, 0) };
        let want = Cell { screen: to.screen, col: (to.col + dc).clamp(0, g.cols - 1), row: (to.row + dr).clamp(0, g.rows - 1) };
        let c = if taken.contains(&want) { free(grids, &taken, want) } else { want };
        taken.insert(c);
        places.insert(n, c);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}
/// The icon next to `from` in that direction: the nearest one that lies more that way than beside it.
pub fn next(cells: &[Cell], from: usize, way: Way) -> Option<usize> {
    let a = *cells.get(from)?;
    // Screens count as further columns, far apart.
    let x = |c: Cell| c.screen as i32 * 10_000 + c.col;
    let far = |c: Cell| {
        let (dx, dy) = (x(c) - x(a), c.row - a.row);
        let (along, beside) = match way {
            Way::Left => (-dx, dy.abs()),
            Way::Right => (dx, dy.abs()),
            Way::Up => (-dy, dx.abs()),
            Way::Down => (dy, dx.abs()),
        };
        (along > 0 && beside <= along * 2).then_some(along + beside * 3)
    };
    cells.iter().enumerate().filter_map(|(i, c)| Some((far(*c)?, i))).min().map(|m| m.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn grids() -> Vec<Grid> {
        vec![Grid::new((0, 0, 1920, 1080), 1.0), Grid::new((0, 0, 1920, 1200), 1.25)]
    }
    fn c(screen: usize, col: i32, row: i32) -> Cell {
        Cell { screen, col, row }
    }
    #[test]
    fn a_point_finds_the_cell_it_lies_in() {
        let g = grids()[0];
        assert_eq!((g.cols, g.rows), (22, 10));
        let (l, t, r, b) = g.rect(c(0, 2, 3));
        assert_eq!(g.at(0, l, t), c(0, 2, 3));
        assert_eq!(g.at(0, r - 1, b - 1), c(0, 2, 3));
        assert_eq!(g.at(0, -50, 99_999), c(0, 0, 9));
    }
    #[test]
    fn icons_keep_their_places_and_new_ones_fill_the_gaps() {
        let g = grids();
        let kept = BTreeMap::from([("b".to_string(), c(0, 0, 0)), ("far".to_string(), c(1, 3, 2)), ("gone".to_string(), c(0, 0, 1)), ("outside".to_string(), c(0, 90, 0))]);
        let p = arrange(&g, 0, ["a", "b", "far", "outside"].into_iter(), &kept);
        assert_eq!((p["b"], p["far"]), (c(0, 0, 0), c(1, 3, 2)));
        assert_eq!((p["a"], p["outside"]), (c(0, 0, 1), c(0, 0, 2)));
        // The second screen was taken away.
        assert_eq!(arrange(&g[..1], 0, ["far"].into_iter(), &kept)["far"], c(0, 0, 0));
    }
    #[test]
    fn more_icons_than_room_go_to_the_other_screen_and_then_share() {
        let g = vec![Grid { left: 0, top: 0, w: 1, h: 1, cols: 1, rows: 2 }; 2];
        let names: Vec<String> = (0..5).map(|i| i.to_string()).collect();
        let p = arrange(&g, 0, names.iter().map(|s| s.as_str()), &BTreeMap::new());
        assert_eq!((p["1"], p["2"], p["3"]), (c(0, 0, 1), c(1, 0, 0), c(1, 0, 1)));
        assert_eq!(p.len(), 5);
    }
    #[test]
    fn moved_icons_keep_their_shape_and_push_nobody_away() {
        let g = grids();
        let mut p = BTreeMap::from([("a".to_string(), c(0, 0, 0)), ("b".to_string(), c(0, 0, 1)), ("x".to_string(), c(0, 5, 1))]);
        shift(&g, &mut p, &["a".into(), "b".into()], c(0, 0, 0), c(0, 5, 0));
        assert_eq!((p["a"], p["b"], p["x"]), (c(0, 5, 0), c(0, 5, 2), c(0, 5, 1)));
        // Onto itself changes nothing.
        let was = p.clone();
        shift(&g, &mut p, &["x".into()], c(0, 5, 1), c(0, 5, 1));
        assert_eq!(p, was);
    }
    #[test]
    fn arrows_go_to_the_neighbour() {
        let cells = [c(0, 0, 0), c(0, 0, 1), c(0, 1, 0), c(1, 0, 0)];
        assert_eq!(next(&cells, 0, Way::Down), Some(1));
        assert_eq!(next(&cells, 0, Way::Right), Some(2));
        assert_eq!(next(&cells, 2, Way::Right), Some(3));
        assert_eq!(next(&cells, 3, Way::Left), Some(2));
        assert_eq!(next(&cells, 0, Way::Up), None);
        assert_eq!(next(&[], 0, Way::Up), None);
    }
}
