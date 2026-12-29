//! Where things are in the window and in a folder. All in device-independent pixels.
use smooth_shapes::{rect, Rect};
use std::ops::Range;

/// The height of the row with the name of the folder and the tools. The window is taken by it.
pub const TITLE: f32 = 58.0;
/// Where the panes start, under the tools and the tabs.
pub const TOP: f32 = 100.0;
const EDGE: f32 = 10.0;
const GAP: f32 = 8.0;
/// How far the rows and the tabs lie inside the folder's place, and the details with them.
const INSET: f32 = 6.0;

/// What of the window shows at a size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panes {
    pub side: Rect,
    pub card: Rect,
    pub details: Option<Rect>,
    /// The sidebar shows icons only.
    pub narrow: bool,
    pub col_date: bool,
    pub col_kind: bool,
    /// The search field; 0 hides it, and the switch between list and grid with it.
    pub search_w: f32,
}

pub fn panes(w: f32, h: f32, details: bool) -> Panes {
    let narrow = w < 880.0;
    let side_w = if narrow { 52.0 } else { 208.0 };
    let tall = (h - TOP - EDGE).max(0.0);
    // The sidebar is as high as the window.
    let side = rect(EDGE, EDGE, side_w, (h - 2.0 * EDGE).max(0.0));
    let details = (details && !narrow).then(|| rect(w - EDGE - INSET - 252.0, TOP, 252.0, tall));
    let left = side.right() + GAP;
    let right = details.map_or(w - EDGE, |d| d.x - GAP);
    let search_w = if w < 680.0 {
        0.0
    } else if w < 980.0 {
        160.0
    } else {
        206.0
    };
    // The folder runs on to the edge of the window; the panels keep their distance.
    Panes { side, card: rect(left, TOP, (right - left).max(0.0), (h - TOP).max(0.0)), details, narrow, col_date: w >= 800.0, col_kind: w >= 1040.0, search_w }
}

/// The columns of the list, as `(x, width)` from the left of the card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Columns {
    pub name: (f32, f32),
    pub date: Option<(f32, f32)>,
    pub kind: Option<(f32, f32)>,
    pub size: (f32, f32),
}

pub fn columns(width: f32, date: bool, kind: bool) -> Columns {
    const PAD: f32 = 18.0;
    const BETWEEN: f32 = 12.0;
    let mut right = width - PAD;
    let mut take = |w: f32| {
        let at = (right - w, w);
        right -= w + BETWEEN;
        at
    };
    let size = take(84.0);
    let kind_at = kind.then(|| take(120.0));
    let date_at = date.then(|| take(if kind { 104.0 } else { 108.0 }));
    Columns { name: (PAD, (right - PAD).max(0.0)), date: date_at, kind: kind_at, size }
}

pub const ROW: f32 = 36.0;
pub const DRIVE_ROW: f32 = 68.0;
pub const HEADER: f32 = 30.0;
pub const TILE_H: f32 = 140.0;
const TILE_MIN: f32 = 114.0;
const TILE_GAP: f32 = 6.0;
/// Room under the last row, so that the floating pills cover nothing for good.
pub const BOTTOM: f32 = 72.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    /// The heading of a group, by its number.
    Header(usize),
    /// Items from `first`: one in a list, a row of tiles in a grid.
    Items { first: usize, count: usize },
}

/// A folder laid out: what is on which line. Headings and rows from the top down, found by binary search.
#[derive(Clone, Debug, Default)]
pub struct Flow {
    lines: Vec<Line>,
    tops: Vec<f32>,
    /// The height of everything, with the room at the bottom.
    pub height: f32,
    cols: usize,
    /// Left edge and width of a cell, and the step to the next.
    x0: f32,
    cell_w: f32,
    cell_h: f32,
}

impl Flow {
    /// One item per row. `groups` are runs of items, in order and without gaps; empty means no headings.
    pub fn list(count: usize, groups: &[Range<usize>], width: f32, row: f32) -> Flow {
        let mut f = Flow { cols: 1, x0: 6.0, cell_w: (width - 12.0).max(0.0), cell_h: row, ..Flow::default() };
        f.fill(count, groups, 0.0);
        f
    }
    /// Tiles, as many in a row as fit.
    pub fn grid(count: usize, groups: &[Range<usize>], width: f32) -> Flow {
        let inner = (width - 20.0).max(TILE_MIN);
        let cols = (((inner + TILE_GAP) / (TILE_MIN + TILE_GAP)) as usize).max(1);
        let cell_w = (inner - TILE_GAP * (cols - 1) as f32) / cols as f32;
        let mut f = Flow { cols, x0: 10.0, cell_w, cell_h: TILE_H, ..Flow::default() };
        f.fill(count, groups, TILE_GAP);
        f
    }
    fn fill(&mut self, count: usize, groups: &[Range<usize>], gap: f32) {
        let whole = std::iter::once(0..count).collect::<Vec<_>>();
        let headed = !groups.is_empty();
        let groups = if headed { groups } else { &whole[..] };
        let mut y = 0.0;
        for (g, run) in groups.iter().enumerate() {
            if headed {
                self.lines.push(Line::Header(g));
                self.tops.push(y);
                y += HEADER;
            }
            let mut first = run.start;
            while first < run.end.min(count) {
                let n = self.cols.min(run.end.min(count) - first);
                self.lines.push(Line::Items { first, count: n });
                self.tops.push(y);
                y += self.cell_h + gap;
                first += n;
            }
        }
        self.height = y + BOTTOM;
    }
    pub fn cols(&self) -> usize {
        self.cols
    }
    pub fn line(&self, i: usize) -> Option<(Line, f32)> {
        Some((*self.lines.get(i)?, self.tops[i]))
    }
    fn line_height(&self, i: usize) -> f32 {
        match self.lines[i] {
            Line::Header(_) => HEADER,
            Line::Items { .. } => self.cell_h,
        }
    }
    /// The lines that show between two heights.
    pub fn visible(&self, top: f32, bottom: f32) -> Range<usize> {
        let from = self.tops.partition_point(|&t| t <= top).saturating_sub(1);
        let to = self.tops.partition_point(|&t| t < bottom);
        from..to.max(from)
    }
    /// The line an item is on.
    fn line_of(&self, item: usize) -> Option<usize> {
        // A heading has no items, so it is judged by the line after it.
        let ends = |k: usize| {
            self.lines[k..].iter().find_map(|l| match *l {
                Line::Items { first, count } => Some(first + count),
                Line::Header(_) => None,
            })
        };
        let (mut lo, mut hi) = (0, self.lines.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if ends(mid).is_some_and(|end| end <= item) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        (lo..self.lines.len()).find(|&k| matches!(self.lines[k], Line::Items { first, count } if item >= first && item < first + count))
    }
    /// Where an item is, from the top of the folder.
    pub fn cell(&self, item: usize) -> Option<Rect> {
        let l = self.line_of(item)?;
        let Line::Items { first, .. } = self.lines[l] else { return None };
        let x = self.x0 + (item - first) as f32 * (self.cell_w + TILE_GAP);
        Some(rect(x, self.tops[l], self.cell_w, self.cell_h))
    }
    /// Whether item `b` lies right under item `a`, so that their fills can run together.
    pub fn touches(&self, a: usize, b: usize) -> bool {
        self.cell(a).zip(self.cell(b)).is_some_and(|(a, b)| a.x == b.x && a.bottom() == b.y)
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        if y < 0.0 {
            return None;
        }
        let l = self.visible(y, y + 0.01).start;
        let top = *self.tops.get(l)?;
        let Line::Items { first, count } = self.lines[l] else { return None };
        if y >= top + self.line_height(l) || x < self.x0 {
            return None;
        }
        let step = self.cell_w + TILE_GAP;
        let col = ((x - self.x0) / step) as usize;
        (col < count && x < self.x0 + col as f32 * step + self.cell_w).then_some(first + col)
    }
    /// Every item a rectangle touches, its corners given in any order.
    pub fn under(&self, a: (f32, f32), b: (f32, f32)) -> Vec<usize> {
        let (left, right, top, bottom) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
        let mut out = Vec::new();
        for l in self.visible(top.max(0.0), bottom + 0.01) {
            let Line::Items { first, count } = self.lines[l] else { continue };
            if self.tops[l] + self.cell_h <= top {
                continue;
            }
            for c in 0..count {
                let x = self.x0 + c as f32 * (self.cell_w + TILE_GAP);
                if x < right.max(left + 0.01) && x + self.cell_w > left {
                    out.push(first + c);
                }
            }
        }
        out
    }
    /// Where the keyboard goes from `at`. `page` is the height that shows.
    pub fn neighbour(&self, at: Option<usize>, dir: Dir, count: usize, page: f32) -> usize {
        let last = count.saturating_sub(1);
        let Some(at) = at.filter(|&a| a < count) else {
            return if matches!(dir, Dir::End) { last } else { 0 };
        };
        let rows = |from: usize, by: isize| -> usize {
            let Some(l) = self.line_of(from) else { return from };
            let Line::Items { first, .. } = self.lines[l] else { return from };
            let col = from - first;
            let (mut l, mut left, mut got) = (l as isize, by.unsigned_abs(), from);
            while left > 0 {
                l += by.signum();
                let Some(line) = usize::try_from(l).ok().and_then(|l| self.lines.get(l)) else { break };
                if let Line::Items { first, count } = *line {
                    got = first + col.min(count - 1);
                    left -= 1;
                }
            }
            got
        };
        let per_page = ((page / self.cell_h.max(1.0)) as isize - 1).max(1);
        match dir {
            Dir::Left => at.saturating_sub(1),
            Dir::Right => (at + 1).min(last),
            Dir::Up => rows(at, -1),
            Dir::Down => rows(at, 1),
            Dir::PageUp => rows(at, -per_page),
            Dir::PageDown => rows(at, per_page),
            Dir::Home => 0,
            Dir::End => last,
        }
    }
    /// The scroll position that shows an item, moving as little as can be.
    pub fn reveal(&self, item: usize, scroll: f32, view: f32) -> f32 {
        let Some(r) = self.cell(item) else { return self.clamp(scroll, view) };
        // The heading above the first row of a group comes along.
        let head = self.line_of(item).and_then(|l| l.checked_sub(1)).filter(|&l| matches!(self.lines[l], Line::Header(_)));
        let top = head.map_or(r.y, |l| self.tops[l]);
        let s = if top < scroll {
            top
        } else if r.bottom() > scroll + view {
            r.bottom() - view
        } else {
            scroll
        };
        self.clamp(s, view)
    }
    pub fn clamp(&self, scroll: f32, view: f32) -> f32 {
        scroll.min(self.height - view).max(0.0)
    }
}

/// Where a menu of a size goes when asked for at a point, so that all of it is in the window.
pub fn place_menu(x: f32, y: f32, w: f32, h: f32, window: (f32, f32)) -> Rect {
    let x = if x + w + 8.0 > window.0 { window.0 - w - 8.0 } else { x };
    let y = if y + h + 8.0 > window.1 { (y - h).min(window.1 - h - 8.0) } else { y };
    rect(x.max(8.0), y.max(8.0), w, h)
}

/// Thumb of a scrollbar: top and length within the track. None when everything fits.
pub fn thumb(scroll: f32, content: f32, view: f32, track: f32) -> Option<(f32, f32)> {
    if content <= view || view <= 0.0 || track <= 0.0 {
        return None;
    }
    let len = (track * view / content).clamp(24.0_f32.min(track), track);
    Some(((track - len) * (scroll / (content - view)).clamp(0.0, 1.0), len))
}

/// The scroll position for a thumb dragged by `by` from where the scroll was.
pub fn thumb_drag(from: f32, by: f32, content: f32, view: f32, track: f32) -> f32 {
    let Some((_, len)) = thumb(from, content, view, track) else { return 0.0 };
    if track - len <= 0.0 {
        return from;
    }
    (from + by * (content - view) / (track - len)).clamp(0.0, content - view)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panes_give_way_as_the_window_narrows() {
        let p = panes(1180.0, 720.0, true);
        assert_eq!((p.side.x, p.side.w, p.card.x, p.details.unwrap().w), (10.0, 208.0, 226.0, 252.0));
        assert_eq!(p.card.right(), p.details.unwrap().x - 8.0);
        assert!(p.col_kind && p.col_date);
        let p = panes(726.0, 700.0, true);
        assert!(p.narrow && p.details.is_none() && !p.col_date && p.search_w == 160.0);
        assert_eq!(panes(500.0, 360.0, true).search_w, 0.0);
    }
    #[test]
    fn columns_end_at_the_padding_and_never_go_negative() {
        let c = columns(700.0, true, true);
        assert_eq!(c.size.0 + c.size.1, 682.0);
        assert_eq!(c.kind.unwrap().0 + 120.0 + 12.0, c.size.0);
        assert_eq!(columns(50.0, true, true).name.1, 0.0);
    }
    #[test]
    fn a_list_with_headings() {
        let f = Flow::list(5, &[0..2, 2..5], 400.0, ROW);
        assert_eq!(f.height, 2.0 * HEADER + 5.0 * ROW + BOTTOM);
        assert_eq!(f.cell(0).unwrap().y, HEADER);
        assert_eq!(f.cell(2).unwrap().y, 2.0 * HEADER + 2.0 * ROW);
        for i in 0..5 {
            let c = f.cell(i).unwrap();
            assert_eq!(f.hit(c.cx(), c.cy()), Some(i));
        }
        assert_eq!(f.cell(5), None);
        assert_eq!(f.hit(100.0, 1.0), None, "a heading");
        assert_eq!(f.hit(100.0, 10_000.0), None);
        assert_eq!(f.hit(2.0, HEADER + 1.0), None, "left of the rows");
        assert_eq!(f.under((0.0, HEADER + 40.0), (50.0, 2.0 * HEADER + 2.0 * ROW + 1.0)), [1, 2]);
        assert_eq!(f.neighbour(Some(1), Dir::Down, 5, 300.0), 2);
        assert_eq!(f.neighbour(Some(0), Dir::Up, 5, 300.0), 0);
        assert_eq!(f.neighbour(None, Dir::End, 5, 300.0), 4);
    }
    #[test]
    fn rows_touch_within_a_group_only() {
        let f = Flow::list(5, &[0..2, 2..5], 400.0, ROW);
        assert!(f.touches(0, 1) && f.touches(2, 3) && f.touches(3, 4));
        assert!(!f.touches(1, 2), "a heading is between them");
        assert!(!f.touches(4, 5) && !f.touches(1, 0));
        let far = Flow::list(100_000, &[], 800.0, ROW);
        assert!(far.touches(99_998, 99_999));
        assert!(!Flow::grid(4, &[], 620.0).touches(0, 1));
    }
    #[test]
    fn a_grid_moves_in_two_directions() {
        // 5 columns: (620 - 20 + 6) / 120.
        let f = Flow::grid(12, &[0..7, 7..12], 620.0);
        assert_eq!(f.cols(), 5);
        assert_eq!(f.neighbour(Some(1), Dir::Down, 12, 500.0), 6);
        assert_eq!(f.neighbour(Some(4), Dir::Down, 12, 500.0), 6, "a short row takes the last");
        assert_eq!(f.neighbour(Some(6), Dir::Down, 12, 500.0), 8, "across a heading");
        let c = f.cell(9).unwrap();
        assert_eq!(f.hit(c.cx(), c.cy()), Some(9));
        let a = f.cell(0).unwrap();
        let b = f.cell(1).unwrap();
        assert_eq!(f.under((a.cx(), a.cy()), (b.cx(), b.cy())), [0, 1]);
    }
    #[test]
    fn a_hundred_thousand_rows_show_only_a_few() {
        let f = Flow::list(100_000, &[], 800.0, ROW);
        let seen = f.visible(1_000_000.0, 1_000_600.0);
        assert!(seen.len() <= 20);
        assert_eq!(f.cell(99_999).unwrap().y, 99_999.0 * ROW);
        assert_eq!(f.reveal(99_999, 0.0, 600.0), 100_000.0 * ROW - 600.0);
        assert_eq!(f.reveal(0, 500.0, 600.0), 0.0);
        assert_eq!(f.clamp(f32::MAX, 600.0), f.height - 600.0);
        assert_eq!(Flow::list(0, &[], 800.0, ROW).visible(0.0, 100.0), 0..0);
    }
    #[test]
    fn menus_stay_inside_and_the_thumb_follows() {
        assert_eq!(place_menu(790.0, 590.0, 200.0, 300.0, (800.0, 600.0)), rect(592.0, 290.0, 200.0, 300.0));
        assert_eq!(place_menu(10.0, 10.0, 200.0, 300.0, (800.0, 600.0)), rect(10.0, 10.0, 200.0, 300.0));
        assert_eq!(thumb(0.0, 100.0, 200.0, 200.0), None);
        assert_eq!(thumb(400.0, 800.0, 400.0, 400.0), Some((200.0, 200.0)));
        assert_eq!(thumb_drag(0.0, 100.0, 800.0, 400.0, 400.0), 200.0);
    }
}
