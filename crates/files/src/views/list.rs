//! The folder: the headings of the columns, the rows or tiles, and what is said when there are none.
use super::{icon, Ui};
use crate::os::icons::{has_own_icon, Size, Want};
use crate::os::read::ReadError;
use crate::state::{Act, Field, State};
use crate::words::w;
use files_core::entry::Entry;
use files_core::kind::{describe, Kind};
use files_core::layout::{columns, Columns, Flow, Line};
use files_core::path::{self, Place};
use files_core::sort::Key;
use files_core::tabs::View;
use files_core::text::{percent, size};
use smooth_compose::painter::Align;
use smooth_shapes::{rect, Rect};

fn sorted_columns(st: &State) -> Columns {
    let p = st.panes();
    columns(p.card.w, p.col_date, p.col_kind)
}

/// What stands still, from the folder's own corner: the column headings and the message of an empty folder.
pub fn card(ui: &mut Ui, st: &State, width: f32, height: f32) {
    let words = w(st.lang());
    if st.view() == View::List && *st.place() != Place::Drives {
        headings(ui, st, width);
    }
    let folder = st.folder();
    let middle = rect(24.0, (height / 2.0 - 60.0).max(40.0), (width - 48.0).max(0.0), 22.0);
    if let Some(e) = folder.error {
        let text = match e {
            ReadError::Denied => words.no_access,
            ReadError::NotFound => words.not_found,
            ReadError::NotReady => words.not_ready,
            ReadError::Network => words.no_network,
            ReadError::Other(_) => words.read_failed,
        };
        ui.icon(icon::WARNING, rect(middle.x, middle.y - 36.0, middle.w, 30.0), 24.0, ui.c.dim);
        ui.center(text, middle, 15.0, 500, ui.c.text);
        let retry = middle.center(120.0, 32.0).offset(0.0, 40.0);
        ui.p.fill(retry, 8.0, ui.c.accent);
        ui.center(words.retry, retry, 13.0, 500, ui.c.on_accent);
        ui.spot(retry, Act::Refresh, words.retry, Some(8.0));
    } else if folder.rows.is_empty() {
        let searching = folder.search.as_ref().is_some_and(|s| s.running);
        let text = if folder.loading {
            words.loading
        } else if searching {
            words.searching
        } else if !folder.query.text.is_empty() {
            words.empty_search
        } else {
            words.empty_folder
        };
        ui.center(text, middle, 15.0, 500, ui.c.text);
        if folder.search.is_none() && !folder.query.text.is_empty() {
            ui.center(words.search_deeper, middle.offset(0.0, 24.0), 12.0, 400, ui.c.dim);
        }
    }
}

fn headings(ui: &mut Ui, st: &State, width: f32) {
    let words = w(st.lang());
    let cols = sorted_columns(st);
    let order = st.tabs.active().order;
    let all = [
        (Some(cols.name), Key::Name, words.col_name, Align::Left),
        (cols.date, Key::Modified, words.col_date, Align::Left),
        (cols.kind, Key::Kind, words.col_kind, Align::Left),
        (Some(cols.size), Key::Size, words.col_size, Align::Right),
    ];
    for (col, key, label, align) in all {
        let Some((x, w)) = col else { continue };
        let r = rect(x, 5.0, w, 24.0);
        let on = order.key == key;
        let text = match (on, order.down) {
            (false, _) => label.to_string(),
            (true, false) => format!("{label} \u{2191}"),
            (true, true) => format!("{label} \u{2193}"),
        };
        let (weight, colour) = if on { (500, ui.c.text) } else { (400, ui.c.dim) };
        match align {
            Align::Right => ui.right(&text, r, 12.0, weight, colour),
            _ => ui.text(&text, r, 12.0, weight, colour),
        }
        // A little wider than the text; two of them meet in the middle of the gap between the columns.
        ui.spot(r.inset(-6.0, 0.0), Act::SortBy(key), label, Some(6.0));
    }
    ui.line(6.0, 34.0, width - 12.0);
}

fn want_of(path: &str, e: &Entry, px: Option<u32>) -> Option<Want> {
    if e.is_dir() {
        return None;
    }
    let ext = e.ext();
    if has_own_icon(&ext) {
        return Some(Want::Own { path: path.into(), size: Size::Large, cloud: e.flags.cloud, modified: e.modified });
    }
    let picture = matches!(Kind::of_ext(&ext), Kind::Image | Kind::Video | Kind::Pdf);
    px.filter(|_| picture && !e.flags.cloud).map(|px| Want::Thumb { path: path.into(), px, cloud: false, modified: e.modified })
}

/// The picture of a row in a square: its own icon or thumbnail if it has one, else the glyph of its kind.
pub fn picture(ui: &Ui, st: &State, row: usize, r: Rect, px: Option<u32>, dim: f32) {
    let Some(e) = st.folder().entry(row) else { return };
    let want = st.path_of(row).and_then(|p| want_of(&p, e, px));
    let thumb = matches!(want, Some(Want::Thumb { .. }));
    match want.and_then(|w| st.picture(w)) {
        Some(b) if thumb => ui.p.image(&b, r.center(82.0, 60.0), 10.0, dim),
        Some(b) => ui.p.image_fit(&b, r.center(r.h * 0.9, r.h * 0.9), dim),
        None => icon::file(ui, Kind::of(e), r, dim),
    }
}

pub fn size_text(st: &State, e: &Entry) -> String {
    if e.is_dir() {
        "\u{2014}".into()
    } else {
        size(e.size, crate::look::decimal(st.lang()))
    }
}

/// The rows that show from `top` (in the folder's own height) for `height`, painted with `top` at 0.
pub fn rows(ui: &mut Ui, st: &State, flow: &Flow, width: f32, top: f32, height: f32) {
    let folder = st.folder();
    let grid = st.view() == View::Grid;
    let mut editing = None;
    for l in flow.visible(top, top + height) {
        let Some((line, y)) = flow.line(l) else { continue };
        let y = y - top;
        match line {
            Line::Header(g) => {
                let Some(group) = folder.groups.get(g) else { continue };
                let label = group.span.label(st.lang());
                ui.text(label, rect(18.0, y + 10.0, (width - 36.0).max(0.0), 16.0), 12.0, 500, ui.c.dim);
            }
            Line::Items { first, count } => {
                for row in first..first + count {
                    let Some(cell) = flow.cell(row) else { continue };
                    let cell = cell.offset(0.0, -top);
                    let renaming = st.rename.as_ref().filter(|r| folder.keys.get(row) == Some(&r.key));
                    if renaming.is_some() {
                        editing = Some((row, cell));
                    }
                    if grid {
                        tile(ui, st, row, cell, renaming.is_some());
                    } else if *st.place() == Place::Drives {
                        drive(ui, st, row, cell);
                    } else {
                        let picked = |r: usize| folder.keys.get(r).is_some_and(|k| folder.sel.is_selected(k));
                        let above = row > 0 && flow.touches(row - 1, row) && picked(row - 1);
                        let below = flow.touches(row, row + 1) && picked(row + 1);
                        line_row(ui, st, row, cell, renaming.is_some(), (above, below));
                    }
                }
            }
        }
    }
    // Last, so that the reason a name is refused lies over the rows below.
    if let Some((row, cell)) = editing {
        rename(ui, st, row, cell, grid);
    }
}

fn state_of(st: &State, row: usize) -> (bool, bool, f32) {
    let folder = st.folder();
    let Some(key) = folder.keys.get(row) else { return (false, false, 1.0) };
    let cut = !st.cut.is_empty() && st.path_of(row).is_some_and(|p| st.cut.contains(&p.to_lowercase()));
    let hidden = folder.entry(row).is_some_and(|e| e.flags.hidden);
    (
        folder.sel.is_selected(key),
        folder.sel.focused() == Some(key),
        if cut {
            0.45
        } else if hidden {
            0.7
        } else {
            1.0
        },
    )
}

/// The fill of a selected row. Where the neighbour is selected too, the corners and the gap between them are left out.
fn run_fill(ui: &mut Ui, contrast: bool, r: Rect, (above, below): (bool, bool)) {
    const ROUND: f32 = 8.0;
    // Cut on whole pixels, so that two fills meet without a seam or a darker line.
    let k = ui.p.scale;
    let snap = |v: f32| (v * k).round() / k;
    let (top, bottom) = (snap(r.y), snap(r.bottom()));
    let (up, down) = (if above { ROUND } else { 0.0 }, if below { ROUND } else { 0.0 });
    ui.p.clip(rect(r.x, top, r.w, bottom - top));
    ui.picked(rect(r.x, top - up, r.w, bottom - top + up + down), ROUND, contrast);
    ui.p.unclip();
}

fn line_row(ui: &mut Ui, st: &State, row: usize, r: Rect, renaming: bool, joined: (bool, bool)) {
    let folder = st.folder();
    let Some(e) = folder.entry(row) else { return };
    let (on, focused, dim) = state_of(st, row);
    if renaming {
        ui.chosen(r, 8.0, st.look.contrast);
    } else if on {
        run_fill(ui, st.look.contrast, r, joined);
    } else {
        // Every other row a shade apart, so that the eye finds the date of a name far to the left of it.
        // Counted from the heading above, so that every group starts alike.
        let start = folder.groups.iter().rfind(|g| g.rows.start <= row).map_or(0, |g| g.rows.start);
        if (row - start) % 2 == 1 {
            ui.p.fill(r, 8.0, ui.c.text.alpha(0.045));
        }
        if focused {
            ui.p.stroke(r, 8.0, 1.0, ui.c.rim);
        }
    }
    picture(ui, st, row, rect(17.0, r.cy() - 12.0, 24.0, 24.0), None, dim);
    if renaming {
        return;
    }
    let cols = sorted_columns(st);
    let (text, faded) = if on { (ui.c.on_accent, ui.c.on_accent.alpha(0.86)) } else { (ui.c.text, ui.c.dim) };
    let (text, faded) = (text.alpha(text.a * dim), faded.alpha(faded.a * dim));
    let name = rect(cols.name.0 + 31.0, r.y, (cols.name.1 - 31.0).max(0.0), r.h);
    ui.text(&e.name, name, 13.0, 400, text);
    // Where a search result was found.
    if let (Some(dir), Some(here)) = (folder.from.get(row_entry(st, row)), st.dir()) {
        let under = dir.get(here.trim_end_matches('\\').len()..).unwrap_or("").trim_start_matches('\\');
        let taken = ui.p.measure(&e.name, 13.0, 400) + 12.0;
        if !under.is_empty() && taken < name.w - 20.0 {
            ui.text(under, rect(name.x + taken, r.y, name.w - taken, r.h), 12.0, 400, faded);
        }
    }
    if let Some((x, w)) = cols.date {
        ui.text(&crate::look::date(e.modified, st.now, st.lang()), rect(x, r.y, w, r.h), 13.0, 400, faded);
    }
    if let Some((x, w)) = cols.kind {
        ui.text(&describe(e, st.lang()), rect(x, r.y, w, r.h), 13.0, 400, faded);
    }
    // A folder has no size to show; a dash in every row of them says nothing.
    let size = if e.is_dir() { String::new() } else { size_text(st, e) };
    ui.right(&size, rect(cols.size.0, r.y, cols.size.1, r.h), 13.0, 400, faded);
}

fn row_entry(st: &State, row: usize) -> usize {
    st.folder().rows.get(row).copied().unwrap_or(usize::MAX)
}

fn drive(ui: &mut Ui, st: &State, row: usize, r: Rect) {
    let words = w(st.lang());
    let Some(e) = st.folder().entry(row) else { return };
    let Some(d) = st.drives.iter().find(|d| d.root == e.name) else { return };
    let (on, focused, _) = state_of(st, row);
    let r = r.inset(0.0, 2.0);
    ui.p.fill(r, 8.0, ui.c.card);
    if on {
        ui.p.stroke(r, 8.0, 2.0, ui.c.accent);
    } else if focused {
        ui.p.stroke(r, 8.0, 1.0, ui.c.rim);
    }
    ui.icon(icon::DRIVE, rect(r.x + 12.0, r.y, 30.0, r.h), 24.0, ui.c.sign());
    let x = r.x + 56.0;
    let w = (r.w - 72.0).clamp(0.0, 360.0);
    ui.text(&st.drive_name(d), rect(x, r.y + 8.0, w, 18.0), 13.0, 500, ui.c.text);
    if let Some((free, total)) = d.free.zip(d.total) {
        ui.p.fill(rect(x, r.y + 31.0, w, 4.0), 2.0, ui.c.track);
        ui.p.fill(rect(x, r.y + 31.0, w * f32::from(percent(total.saturating_sub(free), total)) / 100.0, 4.0), 2.0, ui.c.accent);
        let dec = crate::look::decimal(st.lang());
        ui.text(&format!("{} {} / {}", words.free, size(free, dec), size(total, dec)), rect(x, r.y + 39.0, w, 16.0), 12.0, 400, ui.c.dim);
    }
}

fn tile(ui: &mut Ui, st: &State, row: usize, r: Rect, renaming: bool) {
    let Some(e) = st.folder().entry(row) else { return };
    let (on, focused, dim) = state_of(st, row);
    if on || renaming {
        ui.chosen(r, 10.0, st.look.contrast);
    } else if focused {
        ui.p.stroke(r, 10.0, 1.0, ui.c.rim);
    }
    let art = rect(r.x + 6.0, r.y + 10.0, r.w - 12.0, 62.0);
    picture(ui, st, row, art.center(58.0, 58.0), Some(192), dim);
    if renaming {
        return;
    }
    let text = ui.c.text.alpha(ui.c.text.a * dim);
    let name = rect(r.x + 6.0, r.y + 76.0, r.w - 12.0, 36.0);
    let tall = ui.p.height(&e.name, 13.0, 400, name.w).min(36.0);
    if tall > 20.0 {
        let ink = if on { ui.picked(rect(r.x + 2.0, name.y - 1.0, r.w - 4.0, tall + 2.0), 6.0, false) } else { text };
        ui.wrapped(&e.name, name, 13.0, 400, ink, Align::Center);
    } else {
        // The name of a chosen one carries the colour; over the picture it would hide the thumbnail.
        let ink = if on {
            let w = (ui.p.measure(&e.name, 13.0, 400).ceil() + 14.0).min(r.w - 4.0);
            ui.picked(rect(r.cx() - w / 2.0, name.y - 1.0, w, 20.0), 6.0, false)
        } else {
            text
        };
        ui.center(&e.name, rect(name.x, name.y, name.w, 18.0), 13.0, 400, ink);
    }
    let meta = if e.is_dir() { w(st.lang()).folder.to_string() } else { size_text(st, e) };
    ui.center(&meta, rect(name.x, name.y + tall.max(18.0) + 4.0, name.w, 16.0), 12.0, 400, ui.c.dim);
}

/// The box a name is edited in, for a cell of the list or the grid.
pub fn rename_box(st: &State, cell: Rect, grid: bool) -> Rect {
    if grid {
        rect(cell.x + 3.0, cell.y + 76.0, cell.w - 6.0, 26.0)
    } else {
        let cols = sorted_columns(st);
        rect(cols.name.0 + 23.0, cell.cy() - 13.0, (cols.name.1 - 23.0).clamp(0.0, 340.0), 26.0)
    }
}

fn rename(ui: &mut Ui, st: &State, _row: usize, cell: Rect, grid: bool) {
    let Some(r) = &st.rename else { return };
    let b = rename_box(st, cell, grid);
    ui.p.fill(b, 7.0, ui.c.solid);
    ui.p.stroke(b, 7.0, 1.5, if r.error.is_some() { ui.c.bad } else { ui.c.accent });
    ui.spot(b, Act::RenameField, "", None);
    ui.field(b.inset(8.0, 0.0), &r.field, st.field == Some(Field::Rename), "", 13.0);
    if let Some(why) = &r.error {
        let w = (ui.p.measure(why, 12.0, 400) + 20.0).min(360.0);
        let note = rect(b.x, b.bottom() + 4.0, w, 26.0);
        ui.floating(note, 8.0);
        ui.text(why, note.inset(10.0, 0.0), 12.0, 400, ui.c.bad);
    }
}

/// The folder a row's location is shown as, such as "Minh › Downloads".
pub fn location(st: &State, place: &Place) -> String {
    st.crumbs(place).into_iter().map(|c| c.0).collect::<Vec<_>>().join(" \u{203a} ")
}

/// The folder a path is in, as words.
pub fn location_of(st: &State, path: &str) -> String {
    path::parent(path).map_or_else(|| st.title(&Place::Drives), |p| location(st, &Place::Dir(p)))
}
