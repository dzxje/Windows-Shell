//! The row of tabs with the window's buttons, and the toolbar under it.
use super::{icon, selected, Ui};
use crate::state::{Act, Field, Role, State};
use crate::words::w;
use files_core::path::Place;
use files_core::tabs::View;
use smooth_shapes::color::rgb;
use smooth_shapes::{rect, Rect};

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

/// The width of each tab.
pub fn tab_width(width: f32, tabs: usize) -> f32 {
    // The window's buttons, the button for a new tab, the margins and a little room to take the window by.
    let room = width - 12.0 - 12.0 - 114.0 - 6.0 - 34.0 - 44.0;
    ((room - 4.0 * (tabs.max(1) - 1) as f32) / tabs.max(1) as f32).clamp(36.0, 178.0)
}

pub fn paint(ui: &mut Ui, st: &State) {
    tabs(ui, st);
    toolbar(ui, st);
}

fn tabs(ui: &mut Ui, st: &State) {
    let words = w(st.lang());
    let width = st.size.0;
    let n = st.tabs.len();
    let tw = tab_width(width, n);
    let mut x = 12.0;
    for (i, tab) in st.tabs.all().iter().enumerate() {
        let on = i == st.tabs.active_index();
        let r = rect(x, 11.0, tw, 34.0);
        if on {
            ui.p.fill(r, 17.0, selected(&ui.c));
        }
        let label = st.title(tab.place());
        let close = tw >= 90.0 || on;
        if tw >= 70.0 {
            ui.p.circle(r.x + 18.0, r.cy(), 4.0, if on { ui.c.accent } else { ui.c.track });
            let right = if close { 34.0 } else { 8.0 };
            ui.text(&label, rect(r.x + 30.0, r.y, tw - 30.0 - right, r.h), 13.0, if on { 600 } else { 400 }, if on { ui.c.text } else { ui.c.dim });
        } else {
            ui.p.circle(r.x + 10.0, r.cy(), 4.0, if on { ui.c.accent } else { ui.c.track });
        }
        ui.spot(r, Act::TabSelect(i), &label, Some(17.0)).role = Role::Choice(on);
        if close {
            let c = rect(r.right() - 29.0, r.y + 5.0, 24.0, 24.0);
            ui.icon(icon::CLOSE, c, 9.0, ui.c.dim);
            ui.spot(c, Act::TabClose(i), &format!("{} {label}", words.close_tab), Some(12.0));
        }
        x += tw + 4.0;
    }
    ui.icon_button(rect(x + 2.0, 11.0, 34.0, 34.0), icon::ADD, 14.0, words.new_tab, Act::NewTab, true);

    let button = |i: f32| rect(width - 12.0 - 34.0 - 40.0 * i, 11.0, 34.0, 34.0);
    ui.icon_button(button(2.0), icon::MINIMISE, 11.0, words.minimise, Act::Minimise, true);
    ui.icon_button(button(1.0), if st.maximised { icon::RESTORE } else { icon::MAXIMISE }, 10.0, words.maximise, Act::Maximise, true);
    ui.icon_button(button(0.0), icon::CLOSE, 11.0, words.close, Act::CloseWindow, true);
}

fn toolbar(ui: &mut Ui, st: &State) {
    let words = w(st.lang());
    let panes = st.panes();
    let tab = st.tabs.active();
    for (i, (glyph, label, act, on)) in
        [(icon::BACK, words.back, Act::Back, tab.can_back()), (icon::FORWARD, words.forward, Act::Forward, tab.can_forward()), (icon::UP, words.up, Act::Up, tab.can_up())].into_iter().enumerate()
    {
        ui.icon_button(rect(12.0 + 34.0 * i as f32, 55.0, 34.0, 34.0), glyph, 13.0, label, act, on);
    }
    let b = bar(st.size.0, panes.search_w, panes.narrow);
    crumbs(ui, st, b.crumbs);
    if let Some(r) = b.search {
        search(ui, st, r);
    }
    if let Some(r) = b.views {
        ui.p.fill(r, r.h / 2.0, ui.c.well);
        let grid = st.view() == View::Grid;
        for (i, (glyph, label, view)) in [(icon::LIST, words.list, View::List), (icon::GRID, words.grid, View::Grid)].into_iter().enumerate() {
            let cell = rect(r.x + 2.0 + 34.0 * i as f32, r.y + 2.0, 34.0, 32.0);
            let on = grid == (view == View::Grid);
            if on {
                ui.p.fill(cell, 16.0, selected(&ui.c));
            }
            ui.icon(glyph, cell, 14.0, if on { ui.c.text } else { ui.c.dim });
            ui.spot(cell, Act::View(view), label, Some(16.0)).role = Role::Choice(on);
        }
    }
    ui.icon_button(rect(b.sort.x, 55.0, 34.0, 34.0), icon::SORT, 14.0, words.sort, Act::SortMenu, true);
    if let Some(r) = b.details {
        let cell = rect(r.x, 55.0, 34.0, 34.0);
        if st.config.details {
            ui.p.fill(cell, 17.0, selected(&ui.c));
        }
        ui.icon_button(cell, icon::PANE, 14.0, words.details, Act::ToggleDetails, true);
    }
}

fn crumbs(ui: &mut Ui, st: &State, r: Rect) {
    let words = w(st.lang());
    ui.p.fill(r, r.h / 2.0, ui.c.well);
    if st.field == Some(Field::Path) {
        ui.p.stroke(r, r.h / 2.0, 2.0, ui.c.accent);
        ui.spot(r, Act::PathField, words.edit_path, None).role = Role::Field;
        ui.field(r.inset(16.0, 0.0), &st.path, true, "", 13.0);
        return;
    }
    let all = st.crumbs(st.place());
    let widths: Vec<f32> = all.iter().map(|(label, _)| (ui.p.measure(label, 13.0, 600) + 20.0).min(220.0)).collect();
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
        ui.center(label, cell.inset(6.0, 0.0), 13.0, if last { 600 } else { 400 }, if last { ui.c.text } else { ui.c.dim });
        ui.spot(cell, Act::Go(place.clone()), label, Some(14.0));
        x = cell.right();
    }
    ui.p.unclip();
    ui.spot(rect(x, r.y, (r.right() - x).max(0.0), r.h), Act::EditPath, words.edit_path, None);
}

fn search(ui: &mut Ui, st: &State, r: Rect) {
    let words = w(st.lang());
    let folder = st.folder();
    let focused = st.field == Some(Field::Search);
    ui.p.fill(r, r.h / 2.0, ui.c.well);
    if focused {
        ui.p.stroke(r, r.h / 2.0, 2.0, ui.c.accent);
    }
    ui.icon(icon::SEARCH, rect(r.x + 13.0, r.y, 16.0, r.h), 13.0, ui.c.dim);
    let hint = format!("{} {}", words.search_in, if *st.place() == Place::Drives { st.title(&Place::Drives) } else { st.title(st.place()) });
    ui.spot(r, Act::SearchField, &hint, None).role = Role::Field;
    let filled = !folder.query.text.is_empty();
    let text = rect(r.x + 37.0, r.y, r.w - 37.0 - if filled { 34.0 } else { 10.0 }, r.h);
    ui.field(text, &folder.query, focused, &hint, 13.0);
    if filled {
        let c = rect(r.right() - 31.0, r.y + 5.0, 26.0, 26.0);
        ui.icon(icon::CLOSE, c, 9.0, rgb(0x999999));
        ui.spot(c, Act::ClearSearch, words.clear_search, Some(13.0));
    }
}
