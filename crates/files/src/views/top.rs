//! The row of tabs with the window's buttons, and the toolbar under it.
use super::{icon, Ui};
use crate::state::{Act, Field, Role, State};
use crate::words::w;
use files_core::layout::TITLE;
use files_core::path::Place;
use files_core::tabs::View;
use smooth_shapes::{rect, Rect};
use window::lights::{self, Light};

/// Where the pieces of the toolbar are.
pub struct Bar {
    pub crumbs: Rect,
    pub search: Option<Rect>,
    views: Option<Rect>,
    sort: Rect,
    details: Option<Rect>,
}

pub fn bar(width: f32, search_w: f32, narrow: bool) -> Bar {
    const Y: f32 = 54.0;
    let mut right = width - 12.0;
    let mut take = |w: f32| {
        right -= w;
        let r = rect(right, Y, w, 36.0);
        right -= 8.0;
        r
    };
    let details = (!narrow).then(|| take(34.0));
    let sort = take(34.0);
    let views = (search_w > 0.0).then(|| take(72.0));
    let search = (search_w > 0.0).then(|| take(search_w));
    Bar { crumbs: rect(122.0, Y, (right - 122.0).max(0.0), 36.0), search, views, sort, details }
}

/// Where the tabs begin.
const TABS_X: f32 = 12.0;
/// What is left beside the window's buttons to take the window by.
const DRAG: f32 = 44.0;
/// The middle of the row of tabs.
const MIDDLE: f32 = TITLE / 2.0 + 5.0;

/// The narrowest a tab gets, and what is between two.
const TAB: f32 = 36.0;
const GAP: f32 = 4.0;

/// The room for tabs: without where they begin, the button for a new one with its margin, and the room to take the window by.
fn room(width: f32) -> f32 {
    width - TABS_X - 6.0 - 34.0 - DRAG - lights::WIDTH
}
/// The width of each tab.
pub fn tab_width(width: f32, tabs: usize) -> f32 {
    ((room(width) - GAP * (tabs.max(1) - 1) as f32) / tabs.max(1) as f32).clamp(TAB, 178.0)
}
/// The tabs there is room for: those around the one that is open. Ctrl+Tab goes on to the others.
fn shown_tabs(width: f32, tabs: usize, active: usize) -> std::ops::Range<usize> {
    let fit = (((room(width) + GAP) / (TAB + GAP)) as usize).clamp(1, tabs.max(1));
    let first = active.saturating_sub(fit / 2).min(tabs.saturating_sub(fit));
    first..(first + fit).min(tabs)
}

pub fn paint(ui: &mut Ui, st: &State) {
    buttons(ui, st);
    tabs(ui, st);
    toolbar(ui, st);
}

/// Minimise, zoom and close at the right.
fn buttons(ui: &mut Ui, st: &State) {
    let words = w(st.lang());
    let look = lights::Look {
        over: st.lights_over,
        active: !st.inactive,
        contrast: st.look.contrast,
        down: st.light_down.filter(|_| st.lights_over),
        maximized: st.maximised,
        grey: lights::grey(&ui.c),
        text: ui.c.text,
    };
    lights::draw(ui.p, MIDDLE, &look);
    for (light, label, act) in [(Light::Minimise, words.minimise, Act::Minimise), (Light::Zoom, words.maximise, Act::Maximise), (Light::Close, words.close, Act::CloseWindow)] {
        ui.spot(lights::hit_rect(light, st.size.0, MIDDLE), act, label, None);
    }
}

fn tabs(ui: &mut Ui, st: &State) {
    let words = w(st.lang());
    let shown = shown_tabs(st.size.0, st.tabs.len(), st.tabs.active_index());
    let tw = tab_width(st.size.0, shown.len());
    let mut x = TABS_X;
    for (i, tab) in st.tabs.all().iter().enumerate().skip(shown.start).take(shown.len()) {
        let on = i == st.tabs.active_index();
        let r = rect(x, MIDDLE - 16.0, tw, 32.0);
        if on {
            ui.chosen(r, 8.0, st.look.contrast);
        }
        let label = st.title(tab.place());
        let close = tw >= 90.0 || on;
        if tw >= 70.0 {
            ui.p.circle(r.x + 16.0, r.cy(), 3.5, if on { ui.c.accent } else { ui.c.track });
            let right = if close { 32.0 } else { 8.0 };
            ui.text(&label, rect(r.x + 28.0, r.y, tw - 28.0 - right, r.h), 13.0, if on { 500 } else { 400 }, if on { ui.c.text } else { ui.c.dim });
        } else {
            ui.p.circle(r.x + 10.0, r.cy(), 3.5, if on { ui.c.accent } else { ui.c.track });
        }
        ui.spot(r, Act::TabSelect(i), &label, Some(8.0)).role = Role::Choice(on);
        if close {
            let c = rect(r.right() - 28.0, r.y + 4.0, 24.0, 24.0);
            ui.icon(icon::CLOSE, c, 8.0, ui.c.dim);
            ui.spot(c, Act::TabClose(i), &format!("{} {label}", words.close_tab), Some(6.0));
        }
        x += tw + GAP;
    }
    ui.icon_button(rect(x + 2.0, MIDDLE - 17.0, 34.0, 34.0), icon::ADD, 13.0, words.new_tab, Act::NewTab, true);
}

fn toolbar(ui: &mut Ui, st: &State) {
    let words = w(st.lang());
    let panes = st.panes();
    let tab = st.tabs.active();
    for (i, (glyph, label, act, on)) in
        [(icon::BACK, words.back, Act::Back, tab.can_back()), (icon::FORWARD, words.forward, Act::Forward, tab.can_forward()), (icon::UP, words.up, Act::Up, tab.can_up())].into_iter().enumerate()
    {
        ui.icon_button(rect(12.0 + 34.0 * i as f32, 55.0, 34.0, 34.0), glyph, 12.0, label, act, on);
    }
    let b = bar(st.size.0, panes.search_w, panes.narrow);
    crumbs(ui, st, b.crumbs);
    if let Some(r) = b.search {
        search(ui, st, r);
    }
    if let Some(r) = b.views {
        let grid = st.view() == View::Grid;
        for (i, (glyph, label, view)) in [(icon::LIST, words.list, View::List), (icon::GRID, words.grid, View::Grid)].into_iter().enumerate() {
            let cell = rect(r.x + 2.0 + 34.0 * i as f32, r.y + 1.0, 34.0, 34.0);
            let on = grid == (view == View::Grid);
            if on {
                ui.chosen(cell, 8.0, st.look.contrast);
            }
            ui.icon(glyph, cell, 13.0, if on { ui.c.text } else { ui.c.dim });
            ui.spot(cell, Act::View(view), label, Some(8.0)).role = Role::Choice(on);
        }
    }
    ui.icon_button(rect(b.sort.x, 55.0, 34.0, 34.0), icon::SORT, 13.0, words.sort, Act::SortMenu, true);
    if let Some(r) = b.details {
        let cell = rect(r.x, 55.0, 34.0, 34.0);
        if st.config.details {
            ui.chosen(cell, 8.0, st.look.contrast);
        }
        ui.icon_button(cell, icon::PANE, 13.0, words.details, Act::ToggleDetails, true);
    }
}

/// The faint hollow a field or the way sits in.
fn well(ui: &mut Ui, st: &State, r: Rect) {
    ui.p.fill(r, 8.0, ui.c.well.alpha(ui.c.well.a * 0.75));
    if st.look.contrast {
        ui.p.stroke(r, 8.0, 1.0, ui.c.text);
    }
}

fn crumbs(ui: &mut Ui, st: &State, r: Rect) {
    let words = w(st.lang());
    well(ui, st, r);
    if st.field == Some(Field::Path) {
        ui.p.stroke(r, 8.0, 1.5, ui.c.accent);
        ui.spot(r, Act::PathField, words.edit_path, None).role = Role::Field;
        ui.field(r.inset(16.0, 0.0), &st.path, true, "", 13.0);
        return;
    }
    let all = st.crumbs(st.place());
    let widths: Vec<f32> = all.iter().map(|(label, _)| (ui.p.measure(label, 13.0, 500) + 20.0).min(220.0)).collect();
    // Leave out the oldest steps until the rest fit, keeping room to click into the field.
    let room = r.w - 5.0 - 30.0;
    let mut first = 0;
    while first + 1 < all.len() && widths[first..].iter().map(|w| w + 13.0).sum::<f32>() > room {
        first += 1;
    }
    let mut x = r.x + 5.0;
    ui.p.clip(r);
    for (i, (label, place)) in all.iter().enumerate().skip(first) {
        if i > first {
            ui.icon(icon::CHEVRON, rect(x, r.y, 13.0, r.h), 9.0, ui.c.dim);
            x += 13.0;
        }
        let last = i + 1 == all.len();
        let cell = rect(x, r.y + 4.0, widths[i].min((r.right() - x - 24.0).max(0.0)), 28.0);
        ui.center(label, cell.inset(6.0, 0.0), 13.0, if last { 500 } else { 400 }, if last { ui.c.text } else { ui.c.dim });
        ui.spot(cell, Act::Go(place.clone()), label, Some(6.0));
        x = cell.right();
    }
    ui.p.unclip();
    ui.spot(rect(x, r.y, (r.right() - x).max(0.0), r.h), Act::EditPath, words.edit_path, None);
}

fn search(ui: &mut Ui, st: &State, r: Rect) {
    let words = w(st.lang());
    let folder = st.folder();
    let focused = st.field == Some(Field::Search);
    well(ui, st, r);
    if focused {
        ui.p.stroke(r, 8.0, 1.5, ui.c.accent);
    }
    ui.icon(icon::SEARCH, rect(r.x + 13.0, r.y, 16.0, r.h), 13.0, ui.c.dim);
    let hint = format!("{} {}", words.search_in, if *st.place() == Place::Drives { st.title(&Place::Drives) } else { st.title(st.place()) });
    ui.spot(r, Act::SearchField, &hint, None).role = Role::Field;
    let filled = !folder.query.text.is_empty();
    let text = rect(r.x + 37.0, r.y, r.w - 37.0 - if filled { 34.0 } else { 10.0 }, r.h);
    ui.field(text, &folder.query, focused, &hint, 13.0);
    if filled {
        let c = rect(r.right() - 31.0, r.y + 5.0, 26.0, 26.0);
        ui.icon(icon::CLOSE, c, 8.0, ui.c.dim);
        ui.spot(c, Act::ClearSearch, words.clear_search, Some(6.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_tabs_than_there_is_room_for() {
        let w = crate::app::LEAST.0;
        for n in 1..=40 {
            for active in 0..n {
                let s = shown_tabs(w, n, active);
                assert!(s.contains(&active) && s.end <= n && (s.len() == n || s.len() >= 7), "{n} {active} {s:?}");
                let ends = TABS_X + s.len() as f32 * (tab_width(w, s.len()) + GAP) + 2.0 + 34.0;
                assert!(ends <= w - lights::WIDTH - DRAG + 0.01, "{n} {active}");
            }
        }
        assert_eq!(shown_tabs(1180.0, 5, 4), 0..5);
    }

    #[test]
    fn tabs_leave_room_to_take_the_window_by() {
        // As many tabs as fit at their smallest in the narrowest window, and fewer.
        for width in [crate::app::LEAST.0, 726.0, 1180.0] {
            for n in 1..=7 {
                let new_tab_ends = TABS_X + n as f32 * (tab_width(width, n) + 4.0) + 2.0 + 34.0;
                assert!(new_tab_ends <= width - lights::WIDTH - DRAG + 0.01, "{width} {n}");
            }
        }
    }
}
