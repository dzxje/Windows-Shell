//! Paints the window: the same frame as the task manager, a search field, and the rows of the page.
use crate::state::State;
use settings::catalog::Page;
use settings::page::{self, Act, Block, Choice, Control, Row};
use smooth_compose::Align;
use smooth_shapes::{rect, Rect};
use window::chrome::{self, nav_entry, nav_footer, Question, BAR};
use window::ui::{Model, Role, SMALL, SWITCH_W};

pub type Ui<'a, 'b> = window::ui::Ui<'a, 'b, State>;

const PAD: f32 = 16.0;
const HEADING: f32 = 24.0;
const SEARCH: f32 = 30.0;
/// How wide the column of a page gets in a wide window.
const COLUMN: f32 = 720.0;
/// Room kept free for the scroll bar.
const SCROLL_PAD: f32 = 10.0;

/// Where every block of the page lies, from the top of the scrolled content.
#[derive(Default)]
pub struct Layout {
    pub places: Vec<(f32, f32)>,
}

pub fn draw(ui: &mut Ui, blocks: &[Block]) -> Layout {
    let st = ui.st;
    let area = ui.p.area();
    chrome::background(ui);

    let mut rest = area;
    let title = ui.t("Cài đặt", "Settings");
    chrome::title_bar(ui, rest.cut_top(BAR), title, st.maximized, !st.inactive, [Act::Minimize, Act::Maximize, Act::Close]);

    let (nav_w, compact) = chrome::nav_width(area.w);
    nav(ui, rest.cut_left(nav_w), compact);

    let room = rect(rest.x + 20.0, rest.y + 8.0, (rest.w - 40.0).max(0.0), (rest.h - 24.0).max(0.0));
    let column = (room.w - SCROLL_PAD).clamp(0.0, COLUMN);
    let mut page = rect(room.x + ((room.w - column) / 2.0).floor().max(0.0), room.y, (column + SCROLL_PAD).min(room.w), room.h);
    search_field(ui, page.cut_top(SEARCH));
    page.cut_top(12.0);
    let heading = if st.query.trim().is_empty() { st.page.names()[usize::from(!ui.st.vi())] } else { ui.t("Kết quả tìm kiếm", "Search results") };
    ui.text(heading, page.cut_top(36.0), 22.0, 600, ui.pal.text, Align::Left);
    page.cut_top(8.0);
    // The bar for scrolling stays at the edge of the window, not of the column.
    let layout = content(ui, page, blocks, room.right() + 8.0);

    if let Some(note) = st.note.as_deref() {
        chrome::note(ui, note);
    }
    if st.ask {
        ask(ui);
    }
    chrome::focus_ring(ui, st.focus.as_ref());
    layout
}

fn nav(ui: &mut Ui, col: Rect, compact: bool) {
    let mut nav = col.inset(12.0, 12.0);
    let footer = nav.cut_bottom(34.0);
    for (i, page) in Page::ALL.into_iter().enumerate() {
        if i > 0 {
            nav.cut_top(2.0);
        }
        // A low window has no room for all of them; Ctrl+1 to 7 and the search still reach every page.
        if nav.h < 34.0 {
            break;
        }
        let label = page.names()[usize::from(!ui.st.vi())];
        let active = ui.st.page == page && ui.st.query.trim().is_empty();
        nav_entry(ui, nav.cut_top(34.0), page.icon(), label, Act::Page(page), active, compact);
    }
    let label = ui.t("English", "Tiếng Việt");
    nav_footer(ui, footer, '\u{E774}', label, Act::Language, compact);
}

fn search_field(ui: &mut Ui, r: Rect) {
    let st = ui.st;
    let r = rect(r.x, r.y, r.w.min(460.0), r.h);
    ui.p.fill(r, SMALL, ui.pal.well);
    if st.typing {
        ui.p.stroke(r, SMALL, 1.5, ui.pal.accent);
    } else if st.look.contrast {
        ui.p.stroke(r, SMALL, 1.0, ui.pal.line);
    }
    ui.glow(r, SMALL, &Act::Search);
    let name = ui.t("Tìm cài đặt", "Find a setting");
    ui.spot_as(r, SMALL, Act::Search, name, Role::Edit);
    let mut inner = r;
    inner.cut_left(10.0);
    ui.p.icon('\u{E721}', inner.cut_left(16.0), 13.0, ui.pal.dim);
    inner.cut_left(8.0);
    if !st.query.is_empty() {
        let clear = inner.cut_right(30.0).inset(3.0, 5.0);
        ui.glow(clear, 6.0, &Act::ClearSearch);
        ui.p.icon('\u{E711}', clear, 10.0, ui.pal.dim);
        let clear_name = ui.t("Xóa tìm kiếm", "Clear the search");
        ui.spot(clear, 6.0, Act::ClearSearch, clear_name);
    }
    inner.cut_right(4.0);
    let (text, color) = if st.query.is_empty() { (ui.t("Tìm cài đặt (Ctrl+F)", "Find a setting (Ctrl+F)"), ui.pal.dim) } else { (st.query.as_str(), ui.pal.text) };
    ui.text(text, inner, 13.0, 400, color, Align::Left);
    if st.typing {
        let w = if st.query.is_empty() { 0.0 } else { ui.p.measure(&st.query, 13.0, 400) };
        let x = (inner.x + w + 1.0).min(inner.right());
        ui.p.fill(rect(x, r.cy() - 8.0, 1.5, 16.0), 0.5, ui.pal.accent);
    }
}

/// How wide the control of a row is, and how high it wants the row to be.
fn control_size(ui: &Ui, c: &Control, room: f32) -> f32 {
    match c {
        Control::None | Control::Radio { .. } => 0.0,
        Control::Value(v) => (ui.p.measure(v, 13.0, 400).ceil() + 2.0).min(room * 0.6),
        Control::Button(b) => ui.button_width(&b.label, false).max(72.0),
        Control::Switch { .. } => 90.0,
        Control::Segments(c) => c.iter().map(|c| ui.button_width(&c.label, false)).sum::<f32>() + 4.0 * c.len().saturating_sub(1) as f32,
        Control::Slider { .. } => (room * 0.55).clamp(200.0, 320.0),
        Control::Link(_) => 20.0,
    }
}

/// The height of a block in a column of this width.
fn height(ui: &Ui, b: &Block, w: f32) -> f32 {
    match b {
        Block::Heading(_) => HEADING,
        Block::Note(s) => ui.p.height(s, 12.0, 400, w - 2.0 * PAD).ceil() + 4.0,
        Block::Row(r) => {
            let lead = if matches!(r.control, Control::Radio { .. }) { 26.0 } else { 0.0 };
            let text_w = (w - 2.0 * PAD - lead - control_size(ui, &r.control, w) - 16.0).max(80.0);
            let title = ui.p.height(&r.title, 13.0, 500, text_w).ceil();
            if r.sub.is_empty() {
                (title + 28.0).max(48.0)
            } else {
                (title + ui.p.height(&r.sub, 12.0, 400, text_w).ceil() + 2.0 + 22.0).max(60.0)
            }
        }
    }
}

fn content(ui: &mut Ui, port: Rect, blocks: &[Block], edge: f32) -> Layout {
    let w = (port.w - SCROLL_PAD).max(0.0);
    let mut layout = Layout::default();
    let mut y = 0.0;
    for (i, b) in blocks.iter().enumerate() {
        y += page::gap(i.checked_sub(1).map(|i| &blocks[i]), b);
        let h = height(ui, b, w);
        layout.places.push((y, h));
        y += h;
    }
    ui.port = port;
    ui.tall = y;
    let scroll = ui.st.scroll;
    ui.clip(port);
    // The rows of a section lie in one box, with hairlines between them.
    for run in page::boxes(blocks) {
        let (top, (at, h)) = (layout.places[run.start].0, layout.places[run.end - 1]);
        let all = rect(port.x, port.y + top - scroll, w, at + h - top);
        if all.bottom() < port.y || all.y > port.bottom() {
            continue;
        }
        ui.card(all);
        for &(at, _) in &layout.places[run.start + 1..run.end] {
            ui.hairline(port.x + PAD, port.y + at - scroll, (w - 2.0 * PAD).max(0.0));
        }
    }
    for (i, (b, &(at, h))) in blocks.iter().zip(&layout.places).enumerate() {
        let r = rect(port.x, port.y + at - scroll, w, h);
        if r.bottom() < port.y || r.y > port.bottom() {
            continue;
        }
        match b {
            Block::Heading(s) => {
                let mut at = rect(r.x + PAD, r.y, r.w - 2.0 * PAD, r.h);
                at.cut_bottom(6.0);
                ui.text(s, at, 12.0, 500, ui.pal.dim, Align::Left);
                ui.spot_as(r, 6.0, Act::Read(i), s, Role::Text);
            }
            Block::Note(s) => {
                ui.paragraph(s, r.inset(PAD, 2.0), 12.0, ui.pal.dim);
                ui.spot_as(r, 6.0, Act::Read(i), s, Role::Text);
            }
            Block::Row(row) => draw_row(ui, r, i, row),
        }
    }
    ui.unclip();
    ui.scrollbar(rect(port.x, port.y, edge - port.x, port.h), ui.tall, scroll);
    layout
}

fn draw_row(ui: &mut Ui, card: Rect, index: usize, row: &Row) {
    if row.key.is_some() && ui.st.found == row.key {
        ui.p.stroke(card.inset(2.0, 2.0), SMALL + 2.0, 1.5, ui.pal.accent);
    }
    let said = if row.sub.is_empty() { row.title.clone() } else { format!("{}. {}", row.title, row.sub) };

    // The whole row is the control of these two; of the others it is only read.
    let under = card.inset(4.0, 4.0);
    match &row.control {
        Control::Link(act) => {
            ui.glow(under, SMALL, act);
            ui.spot(card, SMALL, act.clone(), &said);
        }
        Control::Radio { chosen, act } => {
            ui.glow(under, SMALL, act);
            ui.spot_as(card, SMALL, act.clone(), &said, Role::Choice(*chosen));
        }
        Control::Value(v) => ui.spot_as(card, SMALL, Act::Read(index), &format!("{said}: {v}"), Role::Text),
        _ => ui.spot_as(card, SMALL, Act::Read(index), &said, Role::Text),
    }

    let mut inner = card.inset(PAD, 8.0);
    if let Control::Radio { chosen, .. } = &row.control {
        let dot = inner.cut_left(18.0);
        ui.p.circle(dot.x + 8.0, card.cy(), 7.0, if *chosen { ui.pal.accent } else { ui.pal.track });
        if *chosen {
            ui.p.circle(dot.x + 8.0, card.cy(), 3.0, ui.pal.on_accent);
        }
        inner.cut_left(8.0);
    }
    let width = control_size(ui, &row.control, card.w);
    let side = inner.cut_right(width);
    inner.cut_right(16.0);

    let title_h = ui.p.height(&row.title, 13.0, 500, inner.w.max(80.0)).ceil();
    let sub_h = if row.sub.is_empty() { 0.0 } else { ui.p.height(&row.sub, 12.0, 400, inner.w.max(80.0)).ceil() + 2.0 };
    let mut text = rect(inner.x, card.cy() - (title_h + sub_h) / 2.0, inner.w, title_h + sub_h);
    ui.p.text(&row.title, text.cut_top(title_h), style(13.0, 500, ui.pal.text));
    if !row.sub.is_empty() {
        text.cut_top(2.0);
        ui.paragraph(&row.sub, text, 12.0, ui.pal.dim);
    }

    let middle = rect(side.x, card.cy() - 15.0, side.w, 30.0);
    match &row.control {
        Control::None | Control::Radio { .. } => {}
        Control::Value(v) => ui.text(v, middle, 13.0, 400, ui.pal.dim, Align::Right),
        Control::Link(_) => ui.p.icon('\u{E76C}', middle, 11.0, ui.pal.dim),
        Control::Button(b) => {
            ui.button(middle, None, &b.label, b.act.clone(), None, b.able);
            if b.able {
                if let Some(s) = ui.spots.last_mut() {
                    s.name = format!("{}: {}", row.title, b.label);
                }
            }
        }
        Control::Switch { on, able, act } => {
            let mut at = middle;
            let knob = at.cut_right(SWITCH_W);
            ui.switch(knob, *on, *able, act.clone(), &row.title);
            at.cut_right(10.0);
            let state = if *on { ui.t("Bật", "On") } else { ui.t("Tắt", "Off") };
            ui.text(state, at, 12.0, 400, ui.pal.dim, Align::Right);
        }
        Control::Segments(choices) => segments(ui, middle, &row.title, choices),
        Control::Slider { value, able } => slider(ui, middle, &row.title, *value, *able),
    }
}

fn style(size: f32, weight: u16, color: smooth_shapes::color::Color) -> smooth_compose::TextStyle {
    smooth_compose::TextStyle { size, weight, align: Align::Left, color, wrap: true }
}

fn segments(ui: &mut Ui, mut r: Rect, title: &str, choices: &[Choice]) {
    for c in choices {
        let w = ui.button_width(&c.label, false);
        let at = r.cut_left(w);
        r.cut_left(4.0);
        ui.toggle(at, None, &c.label, c.act.clone(), c.chosen, true);
        if let Some(s) = ui.spots.last_mut() {
            s.name = format!("{title}: {}", c.label);
            s.role = Role::Choice(c.chosen);
        }
    }
}

fn slider(ui: &mut Ui, mut r: Rect, title: &str, value: f32, able: bool) {
    let quieter = r.cut_left(28.0).inset(0.0, 1.0);
    let louder = r.cut_right(28.0).inset(0.0, 1.0);
    for (at, glyph, step, name) in [(quieter, '\u{E738}', -5, ui.t("Nhỏ hơn", "Quieter")), (louder, '\u{E710}', 5, ui.t("To hơn", "Louder"))] {
        ui.p.fill(at, SMALL, ui.pal.track);
        ui.p.icon(glyph, at, 11.0, if able { ui.pal.text } else { ui.pal.faint });
        if able {
            ui.glow(at, SMALL, &Act::VolumeStep(step));
            ui.spot(at, SMALL, Act::VolumeStep(step), name);
        }
    }
    let line = r.inset(14.0, 0.0);
    let value = value.clamp(0.0, 1.0);
    let bar = rect(line.x, line.cy() - 2.0, line.w, 4.0);
    ui.p.fill(bar, 2.0, ui.pal.track);
    if able {
        ui.p.fill(rect(bar.x, bar.y, bar.w * value, bar.h), 2.0, ui.pal.accent);
        ui.p.circle(line.x + line.w * value, line.cy(), 7.0, ui.pal.accent);
        // The spot is exactly the line, so that a point on it gives the value.
        let name = format!("{title} {}%", (value * 100.0).round());
        ui.spot_as(line, 8.0, Act::Volume, &name, Role::Slider);
    }
}

fn ask(ui: &mut Ui) {
    let path = ui.st.facts.parts.as_ref().and_then(|p| p.files.path.clone()).unwrap_or_default();
    let head = ui.t("Mở thư mục bằng Tệp?", "Open folders with Files?").to_string();
    let body = if ui.st.vi() {
        format!(
            "Chỉ tài khoản này, trong HKCU\\Software\\Classes, ba lệnh sẽ trỏ tới {path}:\n\
• mở thư mục (Directory)\n• mở ổ đĩa (Drive)\n• phím Win+E\n\n\
Giá trị cũ được ghi vào %LOCALAPPDATA%\\WindowsShell\\before.json trước khi đổi. Tắt công tắc hoặc bấm Khôi phục sẽ đặt lại đúng như cũ.\n\n\
Control Panel, Thùng rác, hộp thoại chọn tệp và “Hiện trong thư mục” vẫn dùng File Explorer."
        )
    } else {
        format!(
            "For this account only, under HKCU\\Software\\Classes, three commands will point to {path}:\n\
• opening a folder (Directory)\n• opening a drive (Drive)\n• the Win+E keys\n\n\
What is there now is written to %LOCALAPPDATA%\\WindowsShell\\before.json first. Switching off, or Restore, puts exactly that back.\n\n\
Control Panel, the Recycle Bin, file dialogs and \"Show in folder\" stay with File Explorer."
        )
    };
    let yes = ui.t("Bật", "Switch on");
    let no = ui.t("Hủy", "Cancel");
    chrome::question(ui, Question { head: &head, body: &body, yes: (yes, Act::Confirm), no: (no, Act::Cancel), stay: Act::Stay, danger: false, width: 520.0 });
}
