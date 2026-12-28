//! Startup apps page: scrollable list with toggles and administrator hints.
use crate::state::Act;
use crate::ui::{Ui, SWITCH_W};
use smooth_compose::Align;
use smooth_shapes::{rect, Rect};

const TITLE_H: f32 = 44.0;
const ROW_H: f32 = 52.0;
const ICON_DOC: char = '\u{E7C3}';

pub fn draw(ui: &mut Ui, mut r: Rect) {
    let title = r.cut_top(TITLE_H);
    ui.text(ui.t("Khởi động cùng Windows", "Startup apps"), title, 22.0, 600, ui.pal.text, Align::Left);

    let note = ui.t("Tắt ở đây giống như trong Task Manager của Windows, và luôn bật lại được.", "Switching off works as in the Task Manager of Windows and can always be undone.");
    let note_h = ui.p.height(note, 12.0, 400, r.w).ceil().max(18.0);
    let sub = r.cut_top(note_h);
    ui.paragraph(note, sub, 12.0, ui.pal.dim);
    r.cut_top(16.0);

    let count = match &ui.st.startup {
        None => {
            ui.text(ui.t("Đang đọc…", "Reading…"), r, 13.0, 400, ui.pal.dim, Align::Center);
            return;
        }
        Some(list) if list.is_empty() => {
            ui.text(ui.t("Không có gì khởi động cùng Windows.", "Nothing starts with Windows."), r, 13.0, 400, ui.pal.dim, Align::Center);
            return;
        }
        Some(list) => list.len(),
    };

    let port = r;
    ui.port = port;
    ui.tall = count as f32 * ROW_H;

    let scroll = ui.st.scroll;
    let scrolls = ui.tall > port.h;
    let row_w = if scrolls { (port.w - 10.0).max(0.0) } else { port.w };
    let first = (scroll / ROW_H).floor().max(0.0) as usize;
    let last = ((scroll + port.h) / ROW_H).ceil().max(0.0) as usize;
    let end = last.min(count);

    ui.clip(port);
    // One box for all of them, with hairlines between.
    ui.card(rect(port.x, port.y - scroll, row_w, ui.tall));
    for i in first..end {
        let Some((title, sub, path, enabled, needs_admin, icon)) = ui.st.startup.as_ref().and_then(|l| l.get(i)).map(|s| {
            let sub = if s.publisher.is_empty() { s.key.clone() } else { s.publisher.clone() };
            let icon = ui.st.icons.get(&s.path).cloned();
            (s.title.clone(), sub, s.path.clone(), s.enabled, s.source.needs_admin(), icon)
        }) else {
            continue;
        };

        let y = port.y + i as f32 * ROW_H - scroll;
        let card = rect(port.x, y, row_w, ROW_H);
        if i > 0 {
            ui.hairline(card.x + 52.0, y, (card.w - 68.0).max(0.0));
        }

        let mut inner = card.inset(16.0, 8.0);
        let icon_slot = inner.cut_left(24.0);
        let icon_r = rect(icon_slot.x, icon_slot.cy() - 12.0, 24.0, 24.0);
        inner.cut_left(12.0);

        match icon {
            Some(Some(bmp)) => ui.p.image_fit(&bmp, icon_r, if enabled { 1.0 } else { 0.45 }),
            Some(None) => ui.p.icon(ICON_DOC, icon_r, 20.0, ui.pal.faint),
            None => {
                if !path.is_empty() && !ui.wanted.contains(&path) {
                    ui.wanted.push(path);
                }
                ui.p.icon(ICON_DOC, icon_r, 20.0, ui.pal.faint);
            }
        }

        let able = !needs_admin || ui.st.elevated;
        let sw_r = inner.cut_right(SWITCH_W);
        ui.switch(sw_r, enabled, able, Act::Startup(i), &title);
        inner.cut_right(10.0);

        let state_label = if enabled { ui.t("Bật", "On") } else { ui.t("Tắt", "Off") };
        let state_w = ui.p.measure(state_label, 12.0, 400).ceil().min(inner.w);
        let state_r = inner.cut_right(state_w);
        ui.text(state_label, state_r, 12.0, 400, ui.pal.dim, Align::Right);

        if !able && card.w >= 480.0 {
            inner.cut_right(12.0);
            let admin_label = ui.t("Cần quyền quản trị", "Needs administrator");
            let admin_w = ui.p.measure(admin_label, 12.0, 400).ceil().min((inner.w * 0.55).max(0.0));
            let admin_r = inner.cut_right(admin_w);
            ui.text(admin_label, admin_r, 12.0, 400, ui.pal.dim, Align::Right);
        }

        inner.cut_right(12.0);
        let title_r = inner.cut_top(20.0);
        ui.text(&title, title_r, 13.0, 500, ui.pal.text, Align::Left);
        ui.text(&sub, inner, 12.0, 400, ui.pal.dim, Align::Left);
    }
    ui.unclip();

    if scrolls && port.h > 0.0 {
        let thumb_h = (port.h * port.h / ui.tall).clamp(24.0, port.h);
        let max_scroll = (ui.tall - port.h).max(1.0);
        let y = port.y + (scroll / max_scroll).clamp(0.0, 1.0) * (port.h - thumb_h);
        ui.p.fill(rect(port.right() - 3.0, y, 3.0, thumb_h), 1.5, ui.pal.faint);
    }
}
