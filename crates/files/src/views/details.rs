//! The pane on the right: a preview, the facts, and the four things most often done.
use super::{button_fill, icon, list, Ui};
use crate::state::{Act, State};
use crate::words::w;
use files_core::kind::{describe, Kind};
use files_core::path::Place;
use files_core::text::{size, thousands};
use smooth_compose::painter::Align;
use smooth_shapes::{rect, Rect};

/// Painted from the pane's own corner.
pub fn paint(ui: &mut Ui, st: &State, width: f32, height: f32) {
    let words = w(st.lang());
    let dec = crate::look::decimal(st.lang());
    ui.p.fill(rect(0.0, 0.0, width, height), 16.0, ui.c.card);
    let folder = st.folder();
    let selected = folder.selected();
    let preview = rect(12.0, 12.0, width - 24.0, 148.0);
    ui.p.fill(preview, 12.0, ui.c.well);
    let art = preview.center(84.0, 84.0);

    let (name, facts): (String, Vec<(&str, String)>) = match selected[..] {
        [row] if folder.entry(row).is_some() => {
            let Some(e) = folder.entry(row) else { return };
            list::picture(ui, st, row, art, Some(192), 1.0);
            let mut facts = vec![(words.col_kind, describe(e, st.lang()))];
            if !e.is_dir() {
                facts.push((words.col_size, size(e.size, dec)));
            }
            if *st.place() != Place::Drives {
                facts.push((words.col_date, crate::look::date(e.modified, st.now, st.lang())));
                facts.push((words.location, st.path_of(row).map_or_else(String::new, |p| list::location_of(st, &p))));
            }
            (e.name.clone(), facts)
        }
        [] => {
            icon::file(ui, Kind::Folder, art, 1.0);
            let bytes: u64 = folder.rows.iter().filter_map(|&i| folder.entries.get(i)).filter(|e| !e.is_dir()).map(|e| e.size).sum();
            let mut facts = vec![(words.item_count, thousands(folder.rows.len() as u64, dec))];
            if *st.place() != Place::Drives {
                facts.push((words.file_size, size(bytes, dec)));
                facts.push((words.location, list::location(st, st.place())));
            }
            (st.title(st.place()), facts)
        }
        _ => {
            icon::file(ui, Kind::Folder, art, 1.0);
            let picked: Vec<_> = selected.iter().filter_map(|&r| folder.entry(r)).collect();
            let dirs = picked.iter().filter(|e| e.is_dir()).count();
            let bytes: u64 = picked.iter().filter(|e| !e.is_dir()).map(|e| e.size).sum();
            let facts =
                vec![(words.total_size, size(bytes, dec)), (words.folders, dirs.to_string()), (words.files, (picked.len() - dirs).to_string()), (words.location, list::location(st, st.place()))];
            (files_core::text::selected(picked.len(), st.lang(), dec), facts)
        }
    };

    let actions_top = height - 12.0 - 62.0 - 6.0 - 52.0;
    let mut y = preview.bottom() + 12.0;
    let tall = ui.p.height(&name, 15.0, 600, width - 24.0).min(63.0);
    ui.wrapped(&name, rect(12.0, y, width - 24.0, tall + 1.0), 15.0, 600, ui.c.text, Align::Left);
    y += tall + 12.0;
    for (k, v) in facts {
        let kw = ui.p.measure(k, 12.0, 400);
        let value = rect(12.0 + kw + 14.0, y, (width - 24.0 - kw - 14.0).max(0.0), 0.0);
        let h = ui.p.height(&v, 12.0, 400, value.w).clamp(16.0, 50.0);
        if y + h > actions_top - 8.0 {
            break;
        }
        ui.text(k, rect(12.0, y, kw + 1.0, 17.0), 12.0, 400, ui.c.dim);
        ui.wrapped(&v, rect(value.x, y, value.w, h + 1.0), 12.0, 400, ui.c.text, Align::Right);
        y += h.max(17.0) + 7.0;
    }

    if actions_top < preview.bottom() + 40.0 {
        return;
    }
    let half = (width - 24.0 - 6.0) / 2.0;
    let any = !selected.is_empty();
    let cells = [
        (rect(12.0, actions_top, half, 62.0), icon::OPEN, words.open, Act::Open, any, true),
        (rect(18.0 + half, actions_top, half, 62.0), icon::COPY, words.copy_path, Act::CopyPath, true, false),
        (rect(12.0, actions_top + 68.0, half, 52.0), icon::RENAME, words.rename, Act::Rename, selected.len() == 1 && st.dir().is_some(), false),
        (rect(18.0 + half, actions_top + 68.0, half, 52.0), icon::ZIP, words.zip_short, Act::Zip, any && st.dir().is_some(), false),
    ];
    for (r, glyph, label, act, on, primary) in cells {
        action(ui, r, glyph, label, act, on, primary);
    }
}

fn action(ui: &mut Ui, r: Rect, glyph: char, label: &str, act: Act, on: bool, primary: bool) {
    let accent = primary && on;
    let fade = if on { 1.0 } else { 0.38 };
    let fill = if accent { ui.c.accent } else { button_fill(&ui.c) };
    ui.p.fill(r, 12.0, fill.alpha(fill.a * fade));
    let ink = if accent { ui.c.on_accent } else { ui.c.text };
    let ink = ink.alpha(ink.a * fade);
    let lines = if ui.p.measure(label, 12.0, 400) > r.w - 12.0 { 2.0 } else { 1.0 };
    let top = r.cy() - (17.0 + 3.0 + 15.0 * lines) / 2.0;
    ui.icon(glyph, rect(r.x, top, r.w, 17.0), 14.0, ink);
    ui.wrapped(label, rect(r.x + 6.0, top + 20.0, r.w - 12.0, 16.0 * lines + 1.0), 12.0, if accent { 600 } else { 400 }, ink, Align::Center);
    if on {
        ui.spot(r, act, label, Some(12.0));
    }
}
