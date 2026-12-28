//! The parts every window has: background, title bar, navigation column, toast, question and focus ring.
use crate::ui::{self, Model, Role, Ui};
use smooth_compose::Align;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};

pub const BAR: f32 = 44.0;
const CAPTION_W: f32 = 46.0;
const NAV_WIDE: f32 = 196.0;
const NAV_COMPACT: f32 = 64.0;
const COMPACT_BELOW: f32 = 860.0;

pub fn maximize_button(w: f32) -> Rect {
    rect(w - 2.0 * CAPTION_W, 0.0, CAPTION_W, BAR)
}

/// How wide the navigation column is in a window of this width, and whether it shows icons only.
pub fn nav_width(w: f32) -> (f32, bool) {
    let compact = w < COMPACT_BELOW;
    (if compact { NAV_COMPACT } else { NAV_WIDE }, compact)
}

pub fn background<M: Model>(ui: &mut Ui<M>) {
    let area = ui.p.area();
    if ui.st.look().clear {
        ui.p.fill_gradient(area, 0.0, &[(0.0, ui.pal.tint.0), (1.0, ui.pal.tint.1)], false);
    } else {
        ui.p.fill(area, 0.0, ui.pal.solid);
    }
}

/// The name of the program and the three buttons of a window: `acts` are minimise, maximise and close.
pub fn title_bar<M: Model>(ui: &mut Ui<M>, mut bar: Rect, title: &str, maximized: bool, acts: [M::Act; 3]) {
    let [minimize, maximize, shut] = acts;
    let close = bar.cut_right(CAPTION_W);
    let max = bar.cut_right(CAPTION_W);
    let min = bar.cut_right(CAPTION_W);

    bar.cut_left(20.0);
    ui.text(title, bar, 13.0, 600, ui.pal.dim, Align::Left);

    let min_name = ui.t("Thu nhỏ", "Minimize");
    ui.glow(min, 0.0, &minimize);
    ui.p.icon('\u{E921}', min, 10.0, ui.pal.text);
    ui.spot(min, 0.0, minimize, min_name);

    let max_glyph = if maximized { '\u{E923}' } else { '\u{E922}' };
    let max_name = if maximized { ui.t("Khôi phục", "Restore") } else { ui.t("Phóng to", "Maximize") };
    ui.glow(max, 0.0, &maximize);
    ui.p.icon(max_glyph, max, 10.0, ui.pal.text);
    ui.spot(max, 0.0, maximize, max_name);

    let close_name = ui.t("Đóng", "Close");
    let close_hover = ui.hovers(&shut);
    if close_hover {
        ui.p.fill(close, 0.0, ui.pal.bad.alpha(0.85));
    }
    let close_ink = if close_hover { ui.pal.solid } else { ui.pal.text };
    ui.p.icon('\u{E8BB}', close, 10.0, close_ink);
    ui.spot(close, 0.0, shut, close_name);
}

pub fn nav_entry<M: Model>(ui: &mut Ui<M>, r: Rect, icon: char, label: &str, act: M::Act, active: bool, compact: bool) {
    if active {
        ui.p.fill(r, ui::SMALL, ui.pal.raised);
        if ui.st.look().contrast {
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
    ui.spot_as(r, ui::SMALL, act, label, Role::Item(active));
}

pub fn nav_footer<M: Model>(ui: &mut Ui<M>, r: Rect, icon: char, label: &str, act: M::Act, compact: bool) {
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

/// A short message at the bottom.
pub fn note<M: Model>(ui: &Ui<M>, note: &str) {
    let area = ui.p.area();
    let max_w = (area.w - 48.0).max(0.0);
    let w = (ui.p.measure(note, 13.0, 400) + 32.0).ceil().min(max_w);
    let pill = rect(area.cx() - w / 2.0, area.bottom() - 56.0, w, 36.0);
    ui.p.fill(pill, 18.0, ui.pal.solid);
    ui.p.stroke(pill, 18.0, 1.0, ui.pal.line);
    ui.text(note, pill.inset(16.0, 0.0), 13.0, 400, ui.pal.text, Align::Center);
}

/// A question that has to be answered before anything else.
pub struct Question<'a, A> {
    pub head: &'a str,
    pub body: &'a str,
    pub yes: (&'a str, A),
    pub no: (&'a str, A),
    /// Takes the click on the card itself and does nothing.
    pub stay: A,
    /// The thing asked for can do harm.
    pub danger: bool,
    pub width: f32,
}

pub fn question<M: Model>(ui: &mut Ui<M>, q: Question<M::Act>) {
    let area = ui.p.area();
    ui.p.fill(area, 0.0, Color::BLACK.alpha(0.45));
    ui.spots.clear();
    let close_name = ui.t("Đóng", "Close");
    ui.spot(area, 0.0, q.no.1.clone(), close_name);

    let card_w = q.width.min((area.w - 32.0).max(0.0));
    let inner_w = (card_w - 48.0).max(0.0);
    let body_h = ui.p.height(q.body, 13.0, 400, inner_w).ceil() + 2.0;
    let card_h = 24.0 + 26.0 + 10.0 + body_h + 20.0 + 34.0 + 24.0;
    let card = area.center(card_w, card_h);

    ui.p.fill(card, 24.0, ui.pal.solid);
    ui.p.stroke(card, 24.0, 1.0, ui.pal.line);

    ui.spot_as(card, 24.0, q.stay, &format!("{} {}", q.head, q.body), Role::Text);

    let mut inner = card.inset(24.0, 24.0);
    ui.text(q.head, inner.cut_top(26.0), 18.0, 600, ui.pal.text, Align::Left);
    inner.cut_top(10.0);
    ui.paragraph(q.body, inner.cut_top(body_h), 13.0, ui.pal.dim);
    inner.cut_top(20.0);

    let mut buttons = inner.cut_top(34.0);
    let yes_w = ui.button_width(q.yes.0, false).max(88.0);
    let no_w = ui.button_width(q.no.0, false).max(88.0);
    let yes_r = buttons.cut_right(yes_w);
    buttons.cut_right(8.0);
    let no_r = buttons.cut_right(no_w);
    let strong = if q.danger { ui.pal.bad } else { ui.pal.accent };
    ui.button(no_r, None, q.no.0, q.no.1, None, true);
    ui.button(yes_r, None, q.yes.0, q.yes.1, Some(strong), true);
}

/// The ring around what has the keyboard.
pub fn focus_ring<M: Model>(ui: &Ui<M>, focus: Option<&M::Act>) {
    if let Some(act) = focus {
        // Search from the end so a foreground control wins over a same-act backdrop spot.
        if let Some(spot) = ui.spots.iter().rev().find(|s| &s.act == act) {
            ui.p.stroke(spot.r.inset(-2.0, -2.0), spot.radius + 2.0, 2.0, ui.pal.accent);
        }
    }
}
