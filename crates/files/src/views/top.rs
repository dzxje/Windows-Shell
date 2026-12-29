//! The row of tabs with the window's buttons, and the toolbar under it.
use super::{icon, Ui};
use crate::state::{Act, Field, Role, State};
use crate::words::w;
use files_core::layout::TITLE;
use files_core::path::Place;
use files_core::tabs::View;
use smooth_shapes::{rect, Rect};
use window::lights::{self, Light};

/// Where the pieces of the row of tools are.
pub struct Bar {
    /// Back, forward and up, in one group.
    steps: Rect,
    /// The name of the folder and the way to it, and the field a path is typed in.
    pub name: Rect,
    pub search: Option<Rect>,
    views: Option<Rect>,
    /// Sorting, and the pane with the details where there is room for it.
    more: Rect,
    details: bool,
}

/// The middle of the row of tools, and of the window's buttons in it.
const MIDDLE: f32 = 30.0;
/// The height of a group of tools, and the width of one tool.
const GROUP: f32 = 32.0;
const TOOL: f32 = 32.0;
const PAD: f32 = 2.0;

fn group(tools: usize) -> f32 {
    TOOL * tools as f32 + 2.0 * PAD
}

pub fn bar(width: f32, left: f32, search_w: f32, narrow: bool) -> Bar {
    const Y: f32 = MIDDLE - GROUP / 2.0;
    let steps = rect(left, Y, group(3), GROUP);
    let mut right = width - lights::WIDTH - 10.0;
    let mut take = |w: f32| {
        right -= w;
        let r = rect(right, Y, w, GROUP);
        right -= 8.0;
        r
    };
    let search = (search_w > 0.0).then(|| take(search_w));
    let more = take(group(if narrow { 1 } else { 2 }));
    let views = (search_w > 0.0).then(|| take(group(2)));
    let x = steps.right() + 14.0;
    Bar { steps, name: rect(x, Y, (right - 4.0 - x).max(0.0), GROUP), search, views, more, details: !narrow }
}

/// The row of tabs: its top and height.
const TABS_Y: f32 = TITLE + 2.0;
const TABS_H: f32 = 32.0;

/// The narrowest a tab gets, and what is between two.
const TAB: f32 = 36.0;
const GAP: f32 = 2.0;

/// The room for tabs in a row this wide: without its edges and the button for a new one.
fn room(width: f32) -> f32 {
    width - 2.0 * PAD - 32.0
}
/// The widest a tab gets, so that a single one does not lie across the window like a bar.
const TAB_MOST: f32 = 300.0;
/// The width of each tab: together they fill the row, unless there are only a few in a wide window.
pub fn tab_width(width: f32, tabs: usize) -> f32 {
    ((room(width) - GAP * (tabs.max(1) - 1) as f32) / tabs.max(1) as f32).clamp(TAB, TAB_MOST)
}
/// The tabs there is room for: those around the one that is open. Ctrl+Tab goes on to the others.
fn shown_tabs(width: f32, tabs: usize, active: usize) -> std::ops::Range<usize> {
    let fit = (((room(width) + GAP) / (TAB + GAP)) as usize).clamp(1, tabs.max(1));
    let first = active.saturating_sub(fit / 2).min(tabs.saturating_sub(fit));
    first..(first + fit).min(tabs)
}

pub fn paint(ui: &mut Ui, st: &State) {
    buttons(ui, st);
    tools(ui, st);
    tabs(ui, st);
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
    let left = st.panes().card.x + 6.0;
    let row = rect(left, TABS_Y, (st.size.0 - 16.0 - left).max(0.0), TABS_H);
    well(ui, st, row, 9.0);
    let shown = shown_tabs(row.w, st.tabs.len(), st.tabs.active_index());
    let tw = tab_width(row.w, shown.len());
    let mut x = row.x + PAD;
    for (i, tab) in st.tabs.all().iter().enumerate().skip(shown.start).take(shown.len()) {
        let on = i == st.tabs.active_index();
        let r = rect(x, row.y + PAD, tw, TABS_H - 2.0 * PAD);
        if on {
            ui.lifted(r, 7.0, st.look.contrast);
        }
        let label = st.title(tab.place());
        let close = tw >= 90.0 || on;
        let side = if close { 28.0 } else { 6.0 };
        ui.center(&label, r.inset(side, 0.0), 13.0, if on { 500 } else { 400 }, if on { ui.c.text } else { ui.c.dim });
        ui.spot(r, Act::TabSelect(i), &label, Some(7.0)).role = Role::Choice(on);
        if close {
            let c = rect(r.right() - 26.0, r.cy() - 11.0, 22.0, 22.0);
            ui.icon(icon::CLOSE, c, 8.0, ui.c.dim);
            ui.spot(c, Act::TabClose(i), &format!("{} {label}", words.close_tab), Some(6.0));
        }
        x += tw + GAP;
    }
    ui.icon_button(rect(row.right() - PAD - 30.0, row.y + PAD, 30.0, TABS_H - 2.0 * PAD), icon::ADD, 12.0, words.new_tab, Act::NewTab, true);
}

fn tools(ui: &mut Ui, st: &State) {
    let words = w(st.lang());
    let panes = st.panes();
    let tab = st.tabs.active();
    let b = bar(st.size.0, panes.card.x + 6.0, panes.search_w, panes.narrow);
    let cell = |g: Rect, i: usize| rect(g.x + PAD + TOOL * i as f32, g.y + PAD, TOOL, g.h - 2.0 * PAD);
    let round = (GROUP - 2.0 * PAD) / 2.0;
    well(ui, st, b.steps, GROUP / 2.0);
    let steps = [(icon::BACK, words.back, Act::Back, tab.can_back()), (icon::FORWARD, words.forward, Act::Forward, tab.can_forward()), (icon::UP, words.up, Act::Up, tab.can_up())];
    for (i, (glyph, label, act, on)) in steps.into_iter().enumerate() {
        tool(ui, cell(b.steps, i), glyph, label, act, on, round);
    }
    name(ui, st, b.name);
    if let Some(g) = b.views {
        well(ui, st, g, GROUP / 2.0);
        for (i, (glyph, label, view)) in [(icon::LIST, words.list, View::List), (icon::GRID, words.grid, View::Grid)].into_iter().enumerate() {
            let r = cell(g, i);
            let on = st.view() == view;
            if on {
                ui.lifted(r, round, st.look.contrast);
            }
            ui.icon(glyph, r, 13.0, if on { ui.c.text } else { ui.c.dim });
            ui.spot(r, Act::View(view), label, Some(round)).role = Role::Choice(on);
        }
    }
    well(ui, st, b.more, GROUP / 2.0);
    tool(ui, cell(b.more, 0), icon::SORT, words.sort, Act::SortMenu, true, round);
    if b.details {
        let r = cell(b.more, 1);
        if st.config.details {
            ui.lifted(r, round, st.look.contrast);
        }
        tool(ui, r, icon::PANE, words.details, Act::ToggleDetails, true, round);
    }
    if let Some(r) = b.search {
        search(ui, st, r);
    }
}

fn tool(ui: &mut Ui, r: Rect, glyph: char, label: &str, act: Act, on: bool, round: f32) {
    ui.icon(glyph, r, 13.0, if on { ui.c.text } else { ui.c.faint });
    if on {
        ui.spot(r, act, label, Some(round));
    }
}

/// The faint hollow a field, a group of tools or the tabs sit in.
fn well(ui: &mut Ui, st: &State, r: Rect, radius: f32) {
    ui.p.fill(r, radius, ui.c.well);
    if st.look.contrast {
        ui.p.stroke(r, radius, 1.0, ui.c.text);
    }
}

/// The name of the folder with how much is in it, and under it the folders it lies in. A click on the name edits the path;
/// what is left beside it moves the window.
fn name(ui: &mut Ui, st: &State, r: Rect) {
    let words = w(st.lang());
    if st.field == Some(Field::Path) {
        well(ui, st, r, 8.0);
        ui.p.stroke(r, 8.0, 1.5, ui.c.accent);
        ui.spot(r, Act::PathField, words.edit_path, None).role = Role::Field;
        ui.field(r.inset(16.0, 0.0), &st.path, true, "", 13.0);
        return;
    }
    let mut all = st.crumbs(st.place());
    let Some((label, _)) = all.pop() else { return };
    let top = if all.is_empty() { rect(r.x, r.y, r.w, r.h) } else { rect(r.x, r.y - 3.0, r.w, 21.0) };
    let taken = (ui.p.measure(&label, 16.0, 600).ceil() + 2.0).min(r.w);
    ui.text(&label, rect(top.x, top.y, taken, top.h), 16.0, 600, ui.c.text);
    ui.spot(rect(top.x, top.y, taken, top.h).inset(-5.0, 0.0), Act::EditPath, words.edit_path, Some(6.0));
    let folder = st.folder();
    if folder.error.is_none() && !folder.loading {
        let count = files_core::text::count(folder.rows.len(), st.lang(), crate::look::decimal(st.lang()));
        let room = r.w - taken - 10.0;
        if ui.p.measure(&count, 12.0, 400) <= room {
            ui.text(&count, rect(r.x + taken + 10.0, top.y + 1.0, room, top.h), 12.0, 400, ui.c.dim);
        }
    }
    // Leave out the oldest steps until the rest fit.
    let widths: Vec<f32> = all.iter().map(|(label, _)| (ui.p.measure(label, 12.0, 400).ceil() + 1.0).min(180.0)).collect();
    let mut first = 0;
    while first + 1 < all.len() && widths[first..].iter().map(|w| w + 16.0).sum::<f32>() > r.w {
        first += 1;
    }
    let mut x = r.x;
    for (i, (label, place)) in all.iter().enumerate().skip(first) {
        if i > first {
            ui.icon(icon::CHEVRON, rect(x + 2.0, r.y + 19.0, 12.0, 16.0), 7.0, ui.c.faint);
            x += 16.0;
        }
        let cell = rect(x, r.y + 18.0, widths[i].min((r.right() - x).max(0.0)), 17.0);
        ui.text(label, cell, 12.0, 400, ui.c.dim);
        ui.spot(cell.inset(-3.0, 0.0), Act::Go(place.clone()), label, Some(4.0));
        x = cell.right();
    }
}

fn search(ui: &mut Ui, st: &State, r: Rect) {
    let words = w(st.lang());
    let folder = st.folder();
    let focused = st.field == Some(Field::Search);
    well(ui, st, r, GROUP / 2.0);
    if focused {
        ui.p.stroke(r, GROUP / 2.0, 1.5, ui.c.accent);
    }
    ui.icon(icon::SEARCH, rect(r.x + 13.0, r.y, 16.0, r.h), 13.0, ui.c.dim);
    let hint = format!("{} {}", words.search_in, if *st.place() == Place::Drives { st.title(&Place::Drives) } else { st.title(st.place()) });
    ui.spot(r, Act::SearchField, &hint, None).role = Role::Field;
    let filled = !folder.query.text.is_empty();
    let text = rect(r.x + 37.0, r.y, r.w - 37.0 - if filled { 34.0 } else { 10.0 }, r.h);
    ui.field(text, &folder.query, focused, &hint, 13.0);
    if filled {
        let c = rect(r.right() - 29.0, r.y + 4.0, 24.0, 24.0);
        ui.icon(icon::CLOSE, c, 8.0, ui.c.dim);
        ui.spot(c, Act::ClearSearch, words.clear_search, Some(12.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the row of tabs starts and how wide it is.
    fn row(width: f32) -> f32 {
        width - 16.0 - files_core::layout::panes(width, 720.0, false).card.x - 6.0
    }

    #[test]
    fn more_tabs_than_there_is_room_for() {
        let w = row(crate::app::LEAST.0);
        for n in 1..=40 {
            for active in 0..n {
                let s = shown_tabs(w, n, active);
                assert!(s.contains(&active) && s.end <= n && (s.len() == n || s.len() >= 7), "{n} {active} {s:?}");
                let ends = PAD + s.len() as f32 * (tab_width(w, s.len()) + GAP) - GAP;
                assert!(ends <= w - PAD - 30.0 + 0.01, "{n} {active}");
            }
        }
        assert_eq!(shown_tabs(row(1180.0), 5, 4), 0..5);
    }

    #[test]
    fn the_tools_leave_room_for_the_name() {
        for width in [crate::app::LEAST.0, 679.0, 680.0, 726.0, 879.0, 880.0, 980.0, 1180.0] {
            let p = files_core::layout::panes(width, 720.0, false);
            let b = bar(width, p.card.x + 6.0, p.search_w, p.narrow);
            assert!(b.name.w >= 100.0, "{width}: {}", b.name.w);
            assert!(b.search.unwrap_or(b.more).right() <= width - lights::WIDTH, "{width}");
        }
    }
}
