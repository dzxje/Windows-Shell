//! The top row of a page: its name, the button for a new task and the search field.
use crate::state::Act;
use crate::ui::{self, Ui};
use smooth_compose::Align;
use smooth_shapes::{rect, Rect};
use window::chrome;

pub fn draw(ui: &mut Ui, mut head: Rect, title: &str, search: Option<&str>) {
    let title_w = (ui.p.measure(title, 20.0, 600).ceil() + 1.0).min(head.w);
    chrome::heading(ui, head.cut_left(title_w), title);
    head.cut_left(16.0);
    if let Some(hint) = search {
        let w = head.w.min(220.0);
        if w >= 90.0 {
            let r = head.cut_right(w);
            field(ui, rect(r.x, r.cy() - 15.0, r.w, 30.0), hint);
            head.cut_right(8.0);
        }
    }
    let label = ui.t("Chạy mới", "Run new");
    let w = ui.button_width(label, true);
    if w <= head.w {
        let r = head.cut_right(w);
        ui.button(rect(r.x, r.cy() - 15.0, w, 30.0), Some('\u{E710}'), label, Act::RunOpen, None, true);
    }
}

fn field(ui: &mut Ui, r: Rect, hint: &str) {
    ui.glow(r, ui::SMALL, &Act::Search);
    let st = ui.st;
    let query = st.view.query.as_str();
    ui.spot_as(r, ui::SMALL, Act::Search, hint, ui::Role::Edit);
    let mut inner = r;
    inner.cut_left(10.0);
    let icon = inner.cut_left(16.0);
    inner.cut_left(8.0);
    inner.cut_right(if query.is_empty() { 10.0 } else { 30.0 });
    typed(ui, r, inner, query, hint, st.typing);
    ui.p.icon('\u{E721}', icon, 13.0, ui.pal.dim);
    if !query.is_empty() {
        let clear = rect(r.right() - 27.0, r.cy() - 12.0, 24.0, 24.0);
        ui.glow(clear, 6.0, &Act::ClearSearch);
        ui.p.icon('\u{E711}', clear, 10.0, ui.pal.dim);
        let name = ui.t("Xóa tìm kiếm", "Clear search");
        ui.spot(clear, 6.0, Act::ClearSearch, name);
    }
}

/// A field with what was typed into it, whose end always shows. The caret is always at the end.
pub fn typed(ui: &mut Ui, r: Rect, inner: Rect, text: &str, hint: &str, typing: bool) {
    ui.p.fill(r, ui::SMALL, ui.pal.well);
    if typing {
        ui.p.stroke(r, ui::SMALL, 1.5, ui.pal.accent);
    } else if ui.st.look.contrast {
        ui.p.stroke(r, ui::SMALL, 1.0, ui.pal.line);
    }
    let room = rect(inner.x, inner.y, (inner.w - 3.0).max(0.0), inner.h);
    let mut caret = room.x;
    if text.is_empty() {
        ui.text(hint, room, 13.0, 400, ui.pal.dim, Align::Left);
    } else {
        let w = ui.p.measure(text, 13.0, 400);
        let shift = (w - room.w).max(0.0);
        ui.p.clip(room);
        ui.text(text, rect(room.x - shift, room.y, w + 2.0, room.h), 13.0, 400, ui.pal.text, Align::Left);
        ui.p.unclip();
        caret += w - shift + 1.0;
    }
    if typing {
        ui.p.fill(rect(caret, inner.cy() - 8.0, 1.5, 16.0), 0.75, ui.pal.text);
    }
}
