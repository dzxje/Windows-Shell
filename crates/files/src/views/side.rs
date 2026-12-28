//! The sidebar: the user's folders, the drives, the Recycle Bin.
use super::{icon, Ui};
use crate::os::places::Place as Known;
use crate::state::{Act, Role, State};
use crate::words::w;
use files_core::path::{self, Place};
use files_core::text::{percent, size};
use smooth_shapes::{rect, Rect};

fn item(ui: &mut Ui, st: &State, r: Rect, glyph: char, label: &str, on: bool, act: Act) {
    let narrow = st.panes().narrow;
    if on {
        ui.chosen(r, 8.0, st.look.contrast);
    }
    ui.icon(glyph, rect(r.x + icon_x(r.w, narrow), r.y, 17.0, r.h), 14.0, if on { ui.c.text } else { ui.c.dim });
    if !narrow {
        ui.text(label, rect(r.x + 37.0, r.y, r.w - 46.0, r.h), 13.0, if on { 500 } else { 400 }, ui.c.text);
    }
    ui.spot(r, act, label, Some(8.0)).role = Role::Choice(on);
}

/// Where the icon of an entry starts: beside its name, or in the middle when there are only icons.
fn icon_x(width: f32, narrow: bool) -> f32 {
    if narrow {
        (width - 17.0) / 2.0
    } else {
        9.0
    }
}

/// How high an entry and a drive are. In a low window the drives lose their bars first, then everything moves closer
/// together, so that the last entries can always be reached.
fn heights(room: f32, entries: usize, drives: usize, narrow: bool) -> (f32, f32) {
    const ROW: f32 = 30.0;
    const BARS: f32 = 60.0;
    // The headings, the line, and 2 between any two.
    let rest = if narrow { 8.0 } else { 68.0 } + 15.0 + 2.0 * (entries + drives) as f32;
    if !narrow && rest + entries as f32 * ROW + drives as f32 * BARS <= room {
        (ROW, BARS)
    } else {
        let row = ((room - rest) / (entries + drives).max(1) as f32).clamp(20.0, ROW).floor();
        (row, row)
    }
}

/// Painted from the sidebar's own corner.
pub fn paint(ui: &mut Ui, st: &State, width: f32) {
    let words = w(st.lang());
    let narrow = st.panes().narrow;
    let here = |p: &str| matches!(st.place(), Place::Dir(d) if path::same(d, p));
    let shown = |k: Known| st.known.iter().any(|(kind, _)| *kind == k);
    let entries = 1 + [Known::Desktop, Known::Downloads, Known::Documents, Known::Pictures, Known::Music, Known::Videos, Known::OneDrive].into_iter().filter(|k| shown(*k)).count();
    let (row, with_bar) = heights(st.panes().side.h, entries, st.drives.len(), narrow);
    let mut y = 0.0;
    let heading = |ui: &mut Ui, y: &mut f32, text: &str, top: f32| {
        if narrow {
            *y += 4.0;
        } else {
            ui.text(text, rect(10.0, *y + top, width - 20.0, 16.0), 12.0, 500, ui.c.dim);
            *y += top + 16.0 + 6.0;
        }
    };
    heading(ui, &mut y, words.quick, 10.0);
    for (kind, glyph) in [
        (Known::Desktop, icon::DESKTOP),
        (Known::Downloads, icon::DOWNLOAD),
        (Known::Documents, icon::DOCUMENT),
        (Known::Pictures, icon::PICTURE),
        (Known::Music, icon::MUSIC),
        (Known::Videos, icon::VIDEO),
    ] {
        let Some((_, dir)) = st.known.iter().find(|(k, _)| *k == kind) else { continue };
        let label = st.known_name(kind).unwrap_or_default();
        item(ui, st, rect(0.0, y, width, row), glyph, &label, here(dir), Act::Go(Place::Dir(dir.clone())));
        y += row + 2.0;
    }
    heading(ui, &mut y, words.drives, 14.0);
    let decimal = crate::look::decimal(st.lang());
    for d in &st.drives {
        let label = st.drive_name(d);
        let room = d.free.zip(d.total);
        let tall = if room.is_none() { row } else { with_bar };
        let r: Rect = rect(0.0, y, width, tall);
        let on = here(&d.root);
        if on {
            ui.chosen(r, 8.0, st.look.contrast);
        }
        let bars = tall > 32.0;
        let pad = if bars { 7.0 } else { 0.0 };
        ui.icon(icon::DRIVE, rect(icon_x(width, narrow), y + pad, 17.0, if bars { 18.0 } else { tall }), 14.0, if on { ui.c.text } else { ui.c.dim });
        let mut spoken = label.clone();
        if !narrow {
            let w = width - 46.0;
            ui.text(&label, rect(37.0, y + pad, w, if bars { 18.0 } else { tall }), 13.0, if on { 500 } else { 400 }, ui.c.text);
            if let Some((free, total)) = room.filter(|_| bars) {
                let bar = rect(37.0, y + 29.0, w, 3.0);
                ui.p.fill(bar, 1.5, ui.c.track);
                let used = f32::from(percent(total.saturating_sub(free), total)) / 100.0;
                ui.p.fill(rect(bar.x, bar.y, bar.w * used, 3.0), 1.5, ui.c.accent);
                let line = format!("{} {} / {}", words.free, size(free, decimal), size(total, decimal));
                ui.text(&line, rect(37.0, y + 37.0, w, 16.0), 12.0, 400, ui.c.dim);
                spoken = format!("{label}, {line}");
            }
        }
        ui.spot(r, Act::Go(Place::Dir(d.root.clone())), &spoken, Some(8.0)).role = Role::Choice(on);
        y += tall + 2.0;
    }
    y += 6.0;
    ui.line(10.0, y, (width - 20.0).max(0.0));
    y += 9.0;
    item(ui, st, rect(0.0, y, width, row), icon::BIN, words.bin, false, Act::RecycleBin);
    y += row + 2.0;
    if let Some((_, dir)) = st.known.iter().find(|(k, _)| *k == Known::OneDrive) {
        item(ui, st, rect(0.0, y, width, row), icon::CLOUD, "OneDrive", here(dir), Act::Go(Place::Dir(dir.clone())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_fits_the_lowest_window() {
        assert_eq!(heights(600.0, 8, 2, false), (30.0, 60.0));
        assert_eq!(heights(450.0, 8, 2, false).1, 30.0, "the bars go first");
        for narrow in [false, true] {
            // The least height of the window, without what is above and below.
            let room = crate::app::LEAST.1 - files_core::layout::TOP - 10.0;
            let (row, drive) = heights(room, 8, 2, narrow);
            let headings = if narrow { 8.0 } else { 68.0 };
            assert!(headings + 15.0 + 8.0 * (row + 2.0) + 2.0 * (drive + 2.0) <= room + 0.5);
        }
    }
}
