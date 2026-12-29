//! The pane on the right: a preview, the facts, and the four things most often done.
use super::{icon, list, Ui};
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
    let panel = rect(0.0, 0.0, width, height);
    ui.p.fill(panel, 12.0, ui.c.panel);
    ui.p.stroke(panel, 12.0, if st.look.contrast { 1.0 } else { 1.0 / ui.p.scale }, ui.c.rim);
    let folder = st.folder();
    let selected = folder.selected();
    let preview = rect(14.0, 14.0, width - 28.0, 148.0);
    ui.p.fill(preview, 12.0, ui.c.well.alpha(ui.c.well.a * 0.7));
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

    let actions_top = height - 14.0 - 34.0 - 6.0 - 34.0;
    let wide = width - 28.0;
    let mut y = preview.bottom() + 16.0;
    let tall = ui.p.height(&name, 15.0, 500, wide).min(63.0);
    ui.wrapped(&name, rect(14.0, y, wide, tall + 1.0), 15.0, 500, ui.c.text, Align::Left);
    y += tall + 12.0;
    for (k, v) in facts {
        let kw = ui.p.measure(k, 12.0, 400);
        let value = rect(14.0 + kw + 14.0, y, (wide - kw - 14.0).max(0.0), 0.0);
        let h = ui.p.height(&v, 12.0, 400, value.w).clamp(16.0, 50.0);
        if y + h > actions_top - 8.0 {
            break;
        }
        ui.text(k, rect(14.0, y, kw + 1.0, 17.0), 12.0, 400, ui.c.dim);
        ui.wrapped(&v, rect(value.x, y, value.w, h + 1.0), 12.0, 400, ui.c.text, Align::Right);
        y += h.max(17.0) + 9.0;
    }

    if actions_top < preview.bottom() + 40.0 {
        return;
    }
    let half = (width - 28.0 - 6.0) / 2.0;
    let any = !selected.is_empty();
    let cell = |column: f32, row: f32| rect(14.0 + column * (half + 6.0), actions_top + row * 40.0, half, 34.0);
    let cells = [
        (cell(0.0, 0.0), icon::OPEN, words.open, words.open, Act::Open, any),
        (cell(1.0, 0.0), icon::COPY, words.copy_path_short, words.copy_path, Act::CopyPath, true),
        (cell(0.0, 1.0), icon::RENAME, words.rename, words.rename, Act::Rename, selected.len() == 1 && st.dir().is_some()),
        (cell(1.0, 1.0), icon::ZIP, words.zip_short, words.zip_short, Act::Zip, any && st.dir().is_some()),
    ];
    for (r, glyph, label, spoken, act, on) in cells {
        action(ui, st.look.contrast, r, (glyph, label, spoken), act, on);
    }
}

/// A quiet button with its picture beside its name. Only the one that opens is tinted.
fn action(ui: &mut Ui, contrast: bool, r: Rect, (glyph, label, spoken): (char, &str, &str), act: Act, on: bool) {
    let primary = act == Act::Open && on;
    let fade = if on { 1.0 } else { 0.38 };
    let fill = if primary { ui.c.accent } else { ui.c.track.alpha(ui.c.track.a * 0.7 * fade) };
    ui.p.fill(r, 8.0, fill);
    if contrast {
        ui.p.stroke(r, 8.0, 1.0, if on { ui.c.text } else { ui.c.faint });
    }
    let ink = if primary { ui.c.on_accent } else { ui.c.text.alpha(ui.c.text.a * fade) };
    let weight = if primary { 500 } else { 400 };
    let text = ui.p.measure(label, 12.0, weight).ceil();
    // Without room for both, the name matters more than the picture.
    if text + 19.0 <= r.w - 4.0 {
        let x = r.cx() - (text + 19.0) / 2.0;
        ui.icon(glyph, rect(x, r.y, 13.0, r.h), 12.0, ink);
        ui.text(label, rect(x + 19.0, r.y, text + 1.0, r.h), 12.0, weight, ink);
    } else {
        ui.center(label, r.inset(2.0, 0.0), 12.0, weight, ink);
    }
    if on {
        ui.spot(r, act, spoken, Some(8.0));
    }
}
