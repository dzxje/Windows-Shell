//! What floats over the bottom of the folder: the news of what was done, the selection, the running job.
use super::{icon, Ui};
use crate::state::{Act, JobKind, State};
use crate::words::w;
use files_core::text::{percent, size};
use smooth_shapes::{rect, Rect};

/// How much of the bottom of the card the pills may take.
pub const HEIGHT: f32 = 136.0;
/// The height of one pill.
const PILL: f32 = 36.0;

fn pill(ui: &mut Ui, r: Rect) {
    ui.floating(r, r.h / 2.0);
    // Takes the clicks between the buttons, so that nothing under the pill gets them.
    ui.spot(r, Act::None, "", None);
}

enum Pill<'a> {
    Selection(String),
    Job(&'a crate::state::Job, String),
}

/// Painted into a strip as wide as the card whose bottom is the card's.
pub fn paint(ui: &mut Ui, st: &State, width: f32, height: f32) {
    let words = w(st.lang());
    let dec = crate::look::decimal(st.lang());
    let mut bottom = height - 18.0;

    let folder = st.folder();
    let selected = folder.selected();
    let mut row: Vec<(Pill, f32)> = Vec::new();
    if !selected.is_empty() && st.dir().is_some() {
        let bytes: u64 = selected.iter().filter_map(|&r| folder.entry(r)).map(|e| e.size).sum();
        let text = format!("{}, {}", files_core::text::count(selected.len(), st.lang(), dec), size(bytes, dec));
        let pw = 16.0 + ui.p.measure(&text, 13.0, 500) + 8.0 + 4.0 * 32.0 + 4.0;
        row.push((Pill::Selection(text), pw));
    }
    if let Some((job, more)) = st.job() {
        let verb = match job.kind {
            JobKind::Move => words.job_move,
            JobKind::Forever | JobKind::Recycle => words.job_delete,
            JobKind::Zip => words.job_zip,
            JobKind::Unzip => words.job_unzip,
            _ => words.job_copy,
        };
        let mut text = format!("{verb} {}", job.what);
        if more > 0 {
            text += &format!(" (+{more} {})", words.more);
        }
        row.push((Pill::Job(job, text), 16.0 + 196.0 + 6.0 + 2.0 * 32.0 + 4.0));
    }
    let both: f32 = row.iter().map(|p| p.1).sum::<f32>() + 8.0 * row.len().saturating_sub(1) as f32;
    // Side by side where there is room, else one above the other.
    let beside = both <= width - 16.0;
    let mut x = (width - both) / 2.0;
    for (what, pw) in row {
        let r = if beside {
            let r = rect(x, bottom - PILL, pw, PILL);
            x += pw + 8.0;
            r
        } else {
            let r = rect((width - pw) / 2.0, bottom - PILL, pw, PILL);
            bottom -= PILL + 8.0;
            r
        };
        pill(ui, r);
        match what {
            Pill::Selection(text) => {
                let tw = ui.p.measure(&text, 13.0, 500);
                ui.text(&text, rect(r.x + 16.0, r.y, tw + 2.0, PILL), 13.0, 500, ui.c.text);
                let mut at = r.x + 16.0 + tw + 8.0;
                let buttons = [(icon::COPY, words.copy, Act::Copy), (icon::MOVE, words.move_to, Act::Cut), (icon::BIN, words.delete, Act::Delete), (icon::RENAME, words.rename, Act::Rename)];
                for (glyph, label, act) in buttons {
                    let on = act != Act::Rename || selected.len() == 1;
                    ui.icon_button(rect(at, r.y + 4.0, 28.0, 28.0), glyph, 13.0, label, act, on);
                    at += 32.0;
                }
            }
            Pill::Job(job, text) => {
                // The number keeps its place at the right, however long the name is.
                let line = rect(r.x + 16.0, r.y + 4.0, 196.0, 17.0);
                let done = if job.total > 0 { format!("{}%", percent(job.done.into(), job.total.into())) } else { String::new() };
                let taken = if done.is_empty() { 0.0 } else { ui.p.measure(&done, 12.0, 400).ceil() + 8.0 };
                ui.text(&text, rect(line.x, line.y, line.w - taken, line.h), 12.0, 400, ui.c.text);
                ui.right(&done, line, 12.0, 400, ui.c.dim);
                let bar = rect(r.x + 16.0, r.y + 25.0, 196.0, 3.0);
                ui.p.fill(bar, 1.5, ui.c.track);
                let part = f32::from(percent(job.done.into(), job.total.into())) / 100.0;
                ui.p.fill(rect(bar.x, bar.y, bar.w * part, 3.0), 1.5, ui.c.accent);
                let at = r.x + 16.0 + 196.0 + 6.0;
                // `tar` cannot be paused, only stopped.
                if !matches!(job.kind, JobKind::Zip | JobKind::Unzip) {
                    let (glyph, label) = if job.paused { (icon::PLAY, words.resume) } else { (icon::PAUSE, words.pause) };
                    ui.icon_button(rect(at, r.y + 4.0, 28.0, 28.0), glyph, 11.0, label, Act::JobPause(job.id), true);
                }
                ui.icon_button(rect(at + 32.0, r.y + 4.0, 28.0, 28.0), icon::CANCEL, 11.0, words.cancel, Act::JobCancel(job.id), true);
            }
        }
    }
    if beside && (selected_shown(st) || st.job().is_some()) {
        bottom -= PILL + 8.0;
    }

    if let Some(t) = &st.toast {
        let undo = if t.undo { ui.p.measure(words.undo, 13.0, 500) + 24.0 + 6.0 } else { 0.0 };
        let tw = ui.p.measure(&t.text, 13.0, 400).min((width - 90.0 - undo).max(0.0));
        let pw = 16.0 + tw + 8.0 + undo + 28.0 + 4.0;
        let r = rect((width - pw) / 2.0, bottom - PILL, pw, PILL);
        pill(ui, r);
        ui.text(&t.text, rect(r.x + 16.0, r.y, tw + 2.0, PILL), 13.0, 400, ui.c.text);
        let mut at = r.x + 16.0 + tw + 8.0;
        if t.undo {
            let b = rect(at, r.y + 4.0, undo - 6.0, 28.0);
            ui.p.fill(b, 14.0, ui.c.accent);
            ui.center(words.undo, b, 13.0, 500, ui.c.on_accent);
            ui.spot(b, Act::Undo, words.undo, Some(14.0));
            at += undo;
        }
        ui.icon_button(rect(at, r.y + 4.0, 28.0, 28.0), icon::CANCEL, 10.0, words.dismiss, Act::CloseToast, true);
    }
}

fn selected_shown(st: &State) -> bool {
    !st.folder().sel.is_empty() && st.dir().is_some()
}
