//! The sidebar: the user's folders, the drives, the Recycle Bin.
use super::{icon, selected, Ui};
use crate::os::places::Place as Known;
use crate::state::{Act, Role, State};
use crate::words::w;
use files_core::path::{self, Place};
use files_core::text::{percent, size};
use smooth_shapes::{rect, Rect};

fn item(ui: &mut Ui, st: &State, r: Rect, glyph: char, label: &str, on: bool, act: Act) {
    let narrow = st.panes().narrow;
    if on {
        ui.p.fill(r, 10.0, selected(&ui.c));
    }
    ui.icon(glyph, rect(r.x + 9.0, r.y, 17.0, 32.0), 15.0, ui.c.text);
    if !narrow {
        ui.text(label, rect(r.x + 37.0, r.y, r.w - 46.0, 32.0), 13.0, if on { 600 } else { 400 }, ui.c.text);
    }
    ui.spot(r, act, label, Some(10.0)).role = Role::Choice(on);
}

/// Painted from the sidebar's own corner.
pub fn paint(ui: &mut Ui, st: &State, width: f32) {
    let words = w(st.lang());
    let narrow = st.panes().narrow;
    let here = |p: &str| matches!(st.place(), Place::Dir(d) if path::same(d, p));
    let mut y = 0.0;
    let heading = |ui: &mut Ui, y: &mut f32, text: &str, top: f32| {
        if narrow {
            *y += 4.0;
        } else {
            ui.text(text, rect(10.0, *y + top, width - 20.0, 16.0), 12.0, 600, ui.c.dim);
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
        item(ui, st, rect(0.0, y, width, 32.0), glyph, &label, here(dir), Act::Go(Place::Dir(dir.clone())));
        y += 34.0;
    }
    heading(ui, &mut y, words.drives, 14.0);
    let decimal = crate::look::decimal(st.lang());
    for d in &st.drives {
        let label = st.drive_name(d);
        let room = d.free.zip(d.total);
        let tall = if narrow || room.is_none() { 32.0 } else { 62.0 };
        let r: Rect = rect(0.0, y, width, tall);
        let on = here(&d.root);
        if on {
            ui.p.fill(r, 10.0, selected(&ui.c));
        }
        let pad = if tall > 32.0 { 7.0 } else { 0.0 };
        ui.icon(icon::DRIVE, rect(9.0, y + pad, 17.0, if tall > 32.0 { 18.0 } else { 32.0 }), 15.0, ui.c.text);
        let mut spoken = label.clone();
        if !narrow {
            let w = width - 46.0;
            ui.text(&label, rect(37.0, y + pad, w, if tall > 32.0 { 18.0 } else { 32.0 }), 13.0, if on { 600 } else { 400 }, ui.c.text);
            if let Some((free, total)) = room {
                let bar = rect(37.0, y + 30.0, w, 4.0);
                ui.p.fill(bar, 2.0, ui.c.track);
                let used = f32::from(percent(total.saturating_sub(free), total)) / 100.0;
                ui.p.fill(rect(bar.x, bar.y, bar.w * used, 4.0), 2.0, ui.c.accent);
                let line = format!("{} {} / {}", words.free, size(free, decimal), size(total, decimal));
                ui.text(&line, rect(37.0, y + 39.0, w, 16.0), 12.0, 400, ui.c.dim);
                spoken = format!("{label}, {line}");
            }
        }
        ui.spot(r, Act::Go(Place::Dir(d.root.clone())), &spoken, Some(10.0)).role = Role::Choice(on);
        y += tall + 2.0;
    }
    y += 6.0;
    ui.line(10.0, y, (width - 20.0).max(0.0));
    y += 9.0;
    item(ui, st, rect(0.0, y, width, 32.0), icon::BIN, words.bin, false, Act::RecycleBin);
    y += 34.0;
    if let Some((_, dir)) = st.known.iter().find(|(k, _)| *k == Known::OneDrive) {
        item(ui, st, rect(0.0, y, width, 32.0), icon::CLOUD, "OneDrive", here(dir), Act::Go(Place::Dir(dir.clone())));
    }
}
