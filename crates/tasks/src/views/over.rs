//! What lies over a page: the menu of a row and the window in which something is started.
use crate::state::{Act, Menu, RunBox};
use crate::ui::{self, Role, Ui};
use smooth_compose::Align;
use smooth_shapes::color::Color;
use smooth_shapes::rect;

const ITEM: f32 = 32.0;
const PAD: f32 = 6.0;

pub fn menu(ui: &mut Ui, m: &Menu) {
    let area = ui.p.area();
    ui.spots.clear();
    let shut = ui.t("Đóng menu", "Close the menu");
    ui.spot(area, 0.0, Act::CloseMenu, shut);
    let ticks = m.items.iter().any(|i| i.ticked);
    let lead = if ticks { 24.0 } else { 0.0 };
    let w = m.items.iter().map(|i| ui.p.measure(&i.label, 13.0, 400)).fold(120.0, f32::max).ceil() + 2.0 * (PAD + 12.0) + lead;
    let h = m.items.len() as f32 * ITEM + 2.0 * PAD;
    // Back into the window where it would reach over the edge.
    let r = rect(m.at.0.min(area.w - w - 8.0).max(8.0), m.at.1.min(area.h - h - 8.0).max(8.0), w, h);
    ui.shadow(r, 10.0);
    ui.p.fill(r, 10.0, if ui.pal.dark { ui.pal.panel } else { ui.pal.solid });
    ui.p.stroke(r, 10.0, if ui.st.look.contrast { 1.0 } else { ui.hair() }, ui.pal.rim);
    let mut inner = r.inset(PAD, PAD);
    for i in &m.items {
        let at = inner.cut_top(ITEM);
        let mut text = at.inset(12.0, 0.0);
        if ticks {
            let tick = text.cut_left(lead);
            if i.ticked {
                ui.p.icon('\u{E73E}', rect(tick.x, tick.y, 14.0, tick.h), 12.0, ui.pal.text);
            }
        }
        if i.able {
            ui.glow(at, ui::SMALL, &i.act);
            let role = if ticks { Role::Choice(i.ticked) } else { Role::Button };
            ui.spot_as(at, ui::SMALL, i.act.clone(), &i.label, role);
        }
        ui.text(&i.label, text, 13.0, 400, if i.able { ui.pal.text } else { ui.pal.faint }, Align::Left);
    }
}

pub fn run(ui: &mut Ui, b: &RunBox) {
    let area = ui.p.area();
    ui.p.fill(area, 0.0, Color::BLACK.alpha(0.45));
    ui.spots.clear();
    let shut = ui.t("Đóng", "Close");
    ui.spot(area, 0.0, Act::Cancel, shut);
    let card = area.center((area.w - 32.0).clamp(0.0, 460.0), 236.0);
    ui.shadow(card, 14.0);
    ui.p.fill(card, 14.0, if ui.pal.dark { ui.pal.panel } else { ui.pal.solid });
    ui.p.stroke(card, 14.0, 1.0, ui.pal.line);
    let head = ui.t("Chạy tác vụ mới", "Run new task");
    ui.spot_as(card, 14.0, Act::Stay, head, Role::Text);

    let mut inner = card.inset(24.0, 22.0);
    ui.text(head, inner.cut_top(24.0), 17.0, 500, ui.pal.text, Align::Left);
    inner.cut_top(4.0);
    let hint = ui.t("Tên chương trình, thư mục, tài liệu hoặc địa chỉ web.", "A program, a folder, a document or a web address.");
    ui.text(hint, inner.cut_top(18.0), 12.0, 400, ui.pal.dim, Align::Left);
    inner.cut_top(12.0);
    let field = inner.cut_top(34.0);
    let name = ui.t("Mở", "Open");
    ui.spot_as(field, ui::SMALL, Act::RunField, name, Role::Edit);
    super::head::typed(ui, field, field.inset(12.0, 0.0), &b.text, ui.t("ví dụ: notepad", "for example: notepad"), true);
    inner.cut_top(10.0);

    // One that has the rights gives them to whatever it starts.
    let (on, able) = (b.admin || ui.st.elevated, !ui.st.elevated);
    let mut row = inner.cut_top(26.0);
    let tick = row.cut_left(18.0).center(18.0, 18.0);
    row.cut_left(10.0);
    ui.p.fill(tick, 5.0, if on { ui.pal.accent } else { ui.pal.track });
    if ui.st.look.contrast {
        ui.p.stroke(tick, 5.0, 1.0, ui.pal.line);
    }
    if on {
        ui.p.icon('\u{E73E}', tick, 11.0, ui.pal.on_accent);
    }
    let label = ui.t("Chạy với quyền quản trị", "Run as administrator");
    ui.text(label, row, 13.0, 400, if able { ui.pal.text } else { ui.pal.dim }, Align::Left);
    if able {
        ui.spot_as(rect(tick.x, row.y, 28.0 + ui.p.measure(label, 13.0, 400) + 6.0, row.h), 6.0, Act::RunAdmin, label, Role::Switch(on));
    }

    let mut foot = card.inset(24.0, 22.0).cut_bottom(34.0);
    let (go, no) = (ui.t("Mở", "Open"), ui.t("Hủy", "Cancel"));
    let r = foot.cut_right(ui.button_width(go, false).max(88.0));
    foot.cut_right(8.0);
    let c = foot.cut_right(ui.button_width(no, false).max(88.0));
    ui.button(c, None, no, Act::Cancel, None, true);
    let accent = ui.pal.accent;
    ui.button(r, None, go, Act::RunGo, Some(accent), !b.text.trim().is_empty());
}
