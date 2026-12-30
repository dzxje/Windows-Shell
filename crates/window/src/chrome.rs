//! The parts every window has: background, title bar, navigation column, toast, question and focus ring.
use crate::lights::{self, Light};
use crate::ui::{self, Model, Role, Ui};
use smooth_compose::Align;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};

/// The row at the top: the name of the page, the search field and the buttons of the window, which is taken by it.
pub const BAR: f32 = 60.0;
const NAV_WIDE: f32 = 212.0;
const NAV_COMPACT: f32 = 66.0;
/// Between the edge of the window and the sidebar.
const EDGE: f32 = 10.0;
const COMPACT_BELOW: f32 = 860.0;

/// The click area of the green button, which Windows treats as its maximise button.
pub fn maximize_button(w: f32) -> Rect {
    lights::hit_rect(Light::Zoom, w, BAR / 2.0)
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

/// The sidebar: a rounded panel as high as the window, with the name of the program on top. Returns where the entries go.
pub fn sidebar<M: Model>(ui: &mut Ui<M>, title: &str) -> Rect {
    let area = ui.p.area();
    let (w, compact) = nav_width(area.w);
    let panel = rect(EDGE, EDGE, w - EDGE, (area.h - 2.0 * EDGE).max(0.0));
    ui.p.fill(panel, ui::RADIUS, ui.pal.panel);
    ui.p.stroke(panel, ui::RADIUS, if ui.st.look().contrast { 1.0 } else { ui.hair() }, ui.pal.rim);
    let mut inner = panel.inset(8.0, 8.0);
    if !compact {
        let name = inner.cut_top(38.0);
        ui.text(title, rect(name.x + 12.0, name.y, name.w - 24.0, 32.0), 16.0, 600, ui.pal.text, Align::Left);
    }
    inner
}

/// The part of the top row that belongs to the page, and the room under it.
pub fn page_room(area: Rect) -> (Rect, Rect) {
    let x = nav_width(area.w).0 + 20.0;
    let head = rect(x, BAR / 2.0 - 16.0, (area.w - lights::WIDTH - 10.0 - x).max(0.0), 32.0);
    let top = BAR + 6.0;
    (head, rect(x, top, (area.w - 20.0 - x).max(0.0), (area.h - top - EDGE).max(0.0)))
}

/// The name of a page.
pub fn heading<M: Model>(ui: &Ui<M>, r: Rect, name: &str) {
    ui.text(name, r, 20.0, 600, ui.pal.text, Align::Left);
}

/// The three buttons at the right. `acts` are minimise, maximise and close.
pub fn title_bar<M: Model>(ui: &mut Ui<M>, maximized: bool, active: bool, acts: [M::Act; 3]) {
    let area = ui.p.area();
    let bar = rect(0.0, 0.0, area.w, BAR);
    let [minimize, maximize, shut] = acts;
    let cy = bar.cy();
    let close_name = ui.t("Đóng", "Close");
    let min_name = ui.t("Thu nhỏ", "Minimize");
    let max_name = if maximized { ui.t("Khôi phục", "Restore") } else { ui.t("Phóng to", "Maximize") };
    let three = [(Light::Minimise, minimize, min_name), (Light::Zoom, maximize, max_name), (Light::Close, shut, close_name)];
    let over = three.iter().any(|(_, act, _)| ui.hovers(act));
    let down = three.iter().find(|(_, act, _)| ui.hovers(act) && ui.st.down() == Some(act)).map(|t| t.0);
    let look = lights::Look { over, active, contrast: ui.st.look().contrast, down, maximized, grey: lights::grey(&ui.pal), text: ui.pal.text };
    lights::draw(ui.p, cy, &look);
    for (light, act, name) in three {
        ui.spot(lights::hit_rect(light, bar.right(), cy), 6.0, act, name);
    }
}

pub fn nav_entry<M: Model>(ui: &mut Ui<M>, r: Rect, icon: char, label: &str, act: M::Act, active: bool, compact: bool) {
    if active {
        ui.chosen(r, ui::SMALL);
    } else {
        ui.glow(r, ui::SMALL, &act);
    }
    let ink = ui.pal.text;
    let tone = if ui.st.look().contrast { ink } else { ui.pal.sign() };
    if compact {
        ui.p.icon(icon, r, 16.0, tone);
    } else {
        let mut inner = r;
        inner.cut_left(12.0);
        let icon_r = inner.cut_left(18.0);
        ui.p.icon(icon, icon_r, 15.0, tone);
        inner.cut_left(10.0);
        inner.cut_right(8.0);
        ui.text(label, inner, 13.0, if active { 500 } else { 400 }, ink, Align::Left);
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
        // In line with the entries above.
        let icon_r = inner.cut_left(18.0);
        ui.p.icon(icon, icon_r, 14.0, ui.pal.dim);
        inner.cut_left(10.0);
        inner.cut_right(6.0);
        ui.text(label, inner, 12.0, 400, ui.pal.dim, Align::Left);
    }
    ui.spot(r, ui::SMALL, act, label);
}

/// What a thing that floats over the page is filled with.
fn floor<M: Model>(ui: &Ui<M>) -> Color {
    if ui.pal.dark || ui.st.look().contrast {
        ui.pal.panel
    } else {
        Color::WHITE
    }
}

/// A short message at the bottom.
pub fn note<M: Model>(ui: &Ui<M>, note: &str) {
    let area = ui.p.area();
    let max_w = (area.w - 48.0).max(0.0);
    let w = (ui.p.measure(note, 13.0, 400) + 32.0).ceil().min(max_w);
    let pill = rect(area.cx() - w / 2.0, area.bottom() - 56.0, w, 36.0);
    ui.shadow(pill, 18.0);
    ui.p.fill(pill, 18.0, floor(ui));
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

    ui.shadow(card, 14.0);
    ui.p.fill(card, 14.0, floor(ui));
    ui.p.stroke(card, 14.0, 1.0, ui.pal.line);

    ui.spot_as(card, 14.0, q.stay, &format!("{} {}", q.head, q.body), Role::Text);

    let mut inner = card.inset(24.0, 24.0);
    ui.text(q.head, inner.cut_top(26.0), 17.0, 500, ui.pal.text, Align::Left);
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
            // The buttons of the title bar are round, though what takes their clicks is not.
            let (r, radius) = lights::ring_of(spot.r, ui.p.area().right()).map_or((spot.r, spot.radius), |r| (r, r.w / 2.0));
            ui.p.stroke(r.inset(-2.0, -2.0), radius + 2.0, 2.0, ui.pal.accent);
        }
    }
}
