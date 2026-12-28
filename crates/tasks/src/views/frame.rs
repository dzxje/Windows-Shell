//! Window chrome: background, title bar, navigation column, active page, toast and confirmation modal.
use crate::state::{Act, Ask, Page};
use crate::ui::{self, Ui};
use smooth_compose::Align;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use tasks_core::text::Lang;

pub const BAR: f32 = 44.0;
const CAPTION_W: f32 = 46.0;
const NAV_WIDE: f32 = 196.0;
const NAV_COMPACT: f32 = 64.0;
const COMPACT_BELOW: f32 = 860.0;

pub fn maximize_button(w: f32) -> Rect {
    rect(w - 2.0 * CAPTION_W, 0.0, CAPTION_W, BAR)
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let area = ui.p.area();
    if st.look.clear {
        ui.p.fill_gradient(area, 0.0, &[(0.0, ui.pal.tint.0), (1.0, ui.pal.tint.1)], false);
    } else {
        ui.p.fill(area, 0.0, ui.pal.solid);
    }

    let mut rest = area;
    title_bar(ui, rest.cut_top(BAR));

    let compact = area.w < COMPACT_BELOW;
    let nav_w = if compact { NAV_COMPACT } else { NAV_WIDE };
    nav_column(ui, rest.cut_left(nav_w), compact);

    let page_r = rect(rest.x + 20.0, rest.y + 8.0, (rest.w - 40.0).max(0.0), (rest.h - 24.0).max(0.0));
    match st.page {
        Page::Processes => super::processes::draw(ui, page_r),
        Page::Performance => super::performance::draw(ui, page_r),
        Page::Startup => super::startup::draw(ui, page_r),
    }

    if let Some(note) = st.note.as_deref() {
        draw_note(ui, area, note);
    }
    if let Some(ask) = st.ask.as_ref() {
        draw_ask(ui, area, ask);
    }
    if let Some(act) = st.focus.as_ref() {
        // Search from the end so a foreground control wins over a same-act backdrop spot.
        if let Some(spot) = ui.spots.iter().rev().find(|s| &s.act == act) {
            ui.p.stroke(spot.r.inset(-2.0, -2.0), spot.radius + 2.0, 2.0, ui.pal.accent);
        }
    }
}

fn title_bar(ui: &mut Ui, mut bar: Rect) {
    let close = bar.cut_right(CAPTION_W);
    let max = bar.cut_right(CAPTION_W);
    let min = bar.cut_right(CAPTION_W);

    bar.cut_left(20.0);
    let title = ui.t("Tác vụ", "Tasks");
    ui.text(title, bar, 13.0, 600, ui.pal.dim, Align::Left);

    let min_name = ui.t("Thu nhỏ", "Minimize");
    ui.glow(min, 0.0, &Act::Minimize);
    ui.p.icon('\u{E921}', min, 10.0, ui.pal.text);
    ui.spot(min, 0.0, Act::Minimize, min_name);

    let maximized = ui.st.maximized;
    let max_glyph = if maximized { '\u{E923}' } else { '\u{E922}' };
    let max_name = if maximized { ui.t("Khôi phục", "Restore") } else { ui.t("Phóng to", "Maximize") };
    ui.glow(max, 0.0, &Act::Maximize);
    ui.p.icon(max_glyph, max, 10.0, ui.pal.text);
    ui.spot(max, 0.0, Act::Maximize, max_name);

    let close_name = ui.t("Đóng", "Close");
    let close_hover = ui.hovers(&Act::Close);
    if close_hover {
        ui.p.fill(close, 0.0, ui.pal.bad.alpha(0.85));
    }
    let close_ink = if close_hover { ui.pal.solid } else { ui.pal.text };
    ui.p.icon('\u{E8BB}', close, 10.0, close_ink);
    ui.spot(close, 0.0, Act::Close, close_name);
}

fn nav_column(ui: &mut Ui, col: Rect, compact: bool) {
    let mut nav = col.inset(12.0, 12.0);
    let items = [
        (Page::Processes, '\u{E9D9}', ui.t("Tiến trình", "Processes")),
        (Page::Performance, '\u{E9D2}', ui.t("Hiệu năng", "Performance")),
        (Page::Startup, '\u{E7B5}', ui.t("Khởi động", "Startup apps")),
    ];
    for (i, (page, icon, label)) in items.into_iter().enumerate() {
        if i > 0 {
            nav.cut_top(4.0);
        }
        let r = nav.cut_top(40.0);
        let active = ui.st.page == page;
        nav_entry(ui, r, icon, label, Act::Page(page), active, compact);
    }

    let lang_r = nav.cut_bottom(40.0);
    if !ui.st.elevated {
        nav.cut_bottom(4.0);
        let elev_r = nav.cut_bottom(40.0);
        let elev_label = ui.t("Chạy với quyền quản trị", "Run as administrator");
        nav_footer(ui, elev_r, '\u{E7EF}', elev_label, Act::Elevate, compact);
    }
    let lang_label = ui.t("English", "Tiếng Việt");
    nav_footer(ui, lang_r, '\u{E774}', lang_label, Act::Language, compact);
}

fn nav_entry(ui: &mut Ui, r: Rect, icon: char, label: &str, act: Act, active: bool, compact: bool) {
    if active {
        ui.p.fill(r, ui::SMALL, ui.pal.raised);
        if ui.st.look.contrast {
            ui.p.stroke(r, ui::SMALL, 1.0, ui.pal.line);
        }
        ui.p.fill(rect(r.x, r.cy() - 8.0, 3.0, 16.0), 1.5, ui.pal.accent);
    }
    ui.glow(r, ui::SMALL, &act);
    let ink = if active { ui.pal.text } else { ui.pal.dim };
    if compact {
        ui.p.icon(icon, r, 16.0, ink);
    } else {
        let mut inner = r;
        inner.cut_left(14.0);
        let icon_r = inner.cut_left(18.0);
        ui.p.icon(icon, icon_r, 16.0, ink);
        inner.cut_left(10.0);
        inner.cut_right(8.0);
        ui.text(label, inner, 13.0, if active { 600 } else { 400 }, ink, Align::Left);
    }
    ui.spot(r, ui::SMALL, act, label);
}

fn nav_footer(ui: &mut Ui, r: Rect, icon: char, label: &str, act: Act, compact: bool) {
    ui.glow(r, ui::SMALL, &act);
    if compact {
        ui.p.icon(icon, r, 15.0, ui.pal.dim);
    } else {
        let mut inner = r;
        inner.cut_left(12.0);
        let icon_r = inner.cut_left(16.0);
        ui.p.icon(icon, icon_r, 15.0, ui.pal.dim);
        inner.cut_left(8.0);
        inner.cut_right(6.0);
        ui.text(label, inner, 12.0, 400, ui.pal.dim, Align::Left);
    }
    ui.spot(r, ui::SMALL, act, label);
}

fn draw_note(ui: &Ui, area: Rect, note: &str) {
    let max_w = (area.w - 48.0).max(0.0);
    let w = (ui.p.measure(note, 13.0, 400) + 32.0).ceil().min(max_w);
    let pill = rect(area.cx() - w / 2.0, area.bottom() - 56.0, w, 36.0);
    ui.p.fill(pill, 18.0, ui.pal.solid);
    ui.p.stroke(pill, 18.0, 1.0, ui.pal.line);
    ui.text(note, pill.inset(16.0, 0.0), 13.0, 400, ui.pal.text, Align::Center);
}

fn draw_ask(ui: &mut Ui, area: Rect, ask: &Ask) {
    ui.p.fill(area, 0.0, Color::BLACK.alpha(0.45));
    ui.spots.clear();
    let close_name = ui.t("Đóng", "Close");
    ui.spot(area, 0.0, Act::Cancel, close_name);

    let head = format!("{} {}?", ui.t("Kết thúc", "End"), ask.title);
    let several = match ui.st.lang {
        Lang::Vi => format!("{} tiến trình sẽ kết thúc cùng lúc. Những gì chưa lưu trong đó sẽ mất.", ask.ids.len()),
        Lang::En => format!("{} processes end at once. What is not saved in them is lost.", ask.ids.len()),
    };
    let body = if ask.critical {
        ui.t("Windows cần tiến trình này. Máy sẽ dừng ngay lập tức và bạn mất những gì chưa lưu.", "Windows needs this process. The computer stops at once and you lose what was not saved.")
    } else if ask.system {
        ui.t("Tiến trình này thuộc về Windows. Kết thúc nó có thể làm một phần của Windows ngừng chạy.", "This process belongs to Windows. Ending it can stop a part of Windows.")
    } else {
        &several
    };
    let card_w = 420.0_f32.min((area.w - 32.0).max(0.0));
    let inner_w = (card_w - 48.0).max(0.0);
    let body_h = ui.p.height(body, 13.0, 400, inner_w).ceil() + 2.0;
    let card_h = 24.0 + 26.0 + 10.0 + body_h + 20.0 + 34.0 + 24.0;
    let card = area.center(card_w, card_h);

    ui.p.fill(card, 24.0, ui.pal.solid);
    ui.p.stroke(card, 24.0, 1.0, ui.pal.line);

    ui.spot(card, 24.0, Act::Stay, &head);

    let mut inner = card.inset(24.0, 24.0);
    ui.text(&head, inner.cut_top(26.0), 18.0, 600, ui.pal.text, Align::Left);
    inner.cut_top(10.0);
    ui.paragraph(body, inner.cut_top(body_h), 13.0, ui.pal.dim);
    inner.cut_top(20.0);

    let mut buttons = inner.cut_top(34.0);
    let end_label = ui.t("Kết thúc", "End");
    let cancel_label = ui.t("Hủy", "Cancel");
    let end_w = ui.button_width(end_label, false).max(88.0);
    let cancel_w = ui.button_width(cancel_label, false).max(88.0);
    let end_r = buttons.cut_right(end_w);
    buttons.cut_right(8.0);
    let cancel_r = buttons.cut_right(cancel_w);
    ui.button(cancel_r, None, cancel_label, Act::Cancel, None, true);
    ui.button(end_r, None, end_label, Act::Confirm, Some(ui.pal.bad), true);
}
