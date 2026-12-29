//! The pages with a table: details, services, users and what was used since the window was opened.
use super::processes::{self, SCROLL_PAD};
use crate::lines::{self, Col, Line, Sign};
use crate::state::{Act, Page, RowKey, Target};
use crate::ui::{self, Ui};
use smooth_compose::Align;
use smooth_shapes::{rect, Rect};
use tasks_core::model::{Run, Verb};

const BAR_H: f32 = 30.0;
const HEAD_H: f32 = 30.0;
/// What is said about the chosen line, under the table.
const FOOT_H: f32 = 56.0;
pub const ROW: f32 = processes::ROW;

pub fn draw(ui: &mut Ui, head: Rect, mut r: Rect) {
    let st = ui.st;
    let (title, search) = match st.page {
        Page::Details => (ui.t("Chi tiết", "Details"), Some(ui.t("Tên, PID, dòng lệnh", "Name, PID, command line"))),
        Page::Services => (ui.t("Dịch vụ", "Services"), Some(ui.t("Tìm dịch vụ", "Search"))),
        Page::Users => (ui.t("Người dùng", "Users"), None),
        _ => (ui.t("Lịch sử ứng dụng", "App history"), Some(ui.t("Tìm ứng dụng", "Search"))),
    };
    super::head::draw(ui, head, title, search);

    match st.page {
        Page::Details => details_bar(ui, r.cut_top(BAR_H)),
        Page::Services => services_bar(ui, r.cut_top(BAR_H)),
        Page::Users => note(ui, r.cut_top(BAR_H), ui.t("Tổng của mọi tiến trình trong phiên đăng nhập.", "All processes of the session together.")),
        _ => note(
            ui,
            r.cut_top(BAR_H),
            ui.t("Tính từ lúc mở cửa sổ này. Windows không cho chương trình khác xem lịch sử cũ hơn.", "Since this window was opened. Windows shows its older history to no other program."),
        ),
    }
    r.cut_top(8.0);

    if let Some((text, quiet)) = about(ui) {
        let foot = r.cut_bottom(FOOT_H);
        r.cut_bottom(8.0);
        ui.card(foot);
        let inner = foot.inset(14.0, 9.0);
        ui.p.clip(inner);
        ui.paragraph(&text, inner, 12.0, if quiet { ui.pal.dim } else { ui.pal.text });
        ui.p.unclip();
        ui.spot_as(foot, ui::RADIUS, Act::Stay, &text, ui::Role::Text);
    }

    let all = lines::columns(st.page);
    let (shown, first) = lines::fitting(all, r.w - SCROLL_PAD);
    let cells = |row: Rect| -> Vec<(usize, Rect)> {
        let mut x = row.x;
        shown
            .iter()
            .map(|&i| {
                let w = if i == 0 { first } else { all[i].width };
                x += w;
                (i, rect(x - w, row.y, w, row.h))
            })
            .collect()
    };
    for (i, c) in cells(r.cut_top(HEAD_H)) {
        heading(ui, c, i, &all[i]);
    }
    ui.hairline(r.x, r.y + 1.0, r.w);
    r.cut_top(6.0);
    list(ui, r, &cells);
}

fn note(ui: &Ui, r: Rect, text: &str) {
    ui.text(text, r, 12.0, 400, ui.pal.dim, Align::Left);
}

/// Buttons from the left, as many as there is room for.
fn buttons(ui: &mut Ui, bar: &mut Rect, all: Vec<(char, &str, Act, bool)>) {
    for (icon, label, act, able) in all {
        let w = ui.button_width(label, true);
        if w > bar.w {
            break;
        }
        ui.button(bar.cut_left(w), Some(icon), label, act, None, able);
        bar.cut_left(8.0);
    }
}

fn details_bar(ui: &mut Ui, mut bar: Rect) {
    let t = ui.st.target();
    let (one, path) = (t.is_some(), t.as_ref().is_some_and(|t| !t.path.is_empty()));
    let all = vec![
        ('\u{E711}', ui.t("Kết thúc", "End task"), Act::End, one),
        ('\u{E9D5}', ui.t("Kết thúc cả cây", "End process tree"), Act::EndTree, one),
        ('\u{E8CB}', ui.t("Ưu tiên", "Priority"), Act::PriorityMenu, one),
        ('\u{E838}', ui.t("Mở vị trí", "Open location"), Act::Reveal, path),
    ];
    buttons(ui, &mut bar, all);
}

fn services_bar(ui: &mut Ui, mut bar: Rect) {
    let s = ui.st.service();
    let (stopped, can_stop) = (s.is_some_and(|s| s.state == Run::Stopped), s.is_some_and(|s| s.can_stop && s.state != Run::Stopping));
    let all = vec![
        ('\u{E768}', ui.t("Chạy", "Start"), Act::Service(Verb::Start), stopped),
        ('\u{E71A}', ui.t("Dừng", "Stop"), Act::Service(Verb::Stop), can_stop),
        ('\u{E72C}', ui.t("Chạy lại", "Restart"), Act::Service(Verb::Restart), can_stop),
    ];
    buttons(ui, &mut bar, all);
    if !ui.st.elevated {
        let text = ui.t("Hầu hết cần quyền quản trị", "Most need administrator rights");
        if ui.p.measure(text, 12.0, 400) + 8.0 <= bar.w {
            ui.text(text, bar, 12.0, 400, ui.pal.dim, Align::Right);
        }
    }
}

/// What there is to say about the chosen line, and whether it is only an excuse.
fn about(ui: &Ui) -> Option<(String, bool)> {
    let st = ui.st;
    match (st.page, st.chosen.as_ref()?) {
        (Page::Details, RowKey::Process(id)) => {
            let p = st.procs.iter().find(|p| p.id == *id)?;
            Some(match &p.command {
                Some(c) => (c.to_string(), false),
                None => (
                    ui.t("Windows không cho xem dòng lệnh của tiến trình này nếu không có quyền quản trị.", "Windows does not show how this one was started without administrator rights.").into(),
                    true,
                ),
            })
        }
        (Page::Services, RowKey::Service(name)) => Some(match st.about.get(name)? {
            Some(text) => (text.clone(), false),
            None => (ui.t("Dịch vụ này không có mô tả.", "This service says nothing about itself.").into(), true),
        }),
        _ => None,
    }
}

fn heading(ui: &mut Ui, r: Rect, i: usize, col: &Col) {
    let (by, up) = ui.st.sorted(ui.st.page);
    let act = Act::Order(i);
    let label = ui.t(col.vi, col.en);
    ui.glow(r, 6.0, &act);
    let (weight, ink) = if by == i { (500, ui.pal.text) } else { (400, ui.pal.dim) };
    let inner = r.inset(8.0, 0.0);
    ui.text(label, inner, 12.0, weight, ink, if col.right { Align::Right } else { Align::Left });
    if by == i {
        let w = ui.p.measure(label, 12.0, weight);
        let x = if col.right { inner.right() - w - 13.0 } else { inner.x + w + 3.0 };
        // Text goes up from A and numbers down from the largest.
        let down = col.right != up;
        ui.p.icon(if down { '\u{E70D}' } else { '\u{E70E}' }, rect(x, r.y, 10.0, r.h), 8.0, ink);
    }
    ui.spot(r, 6.0, act, label);
}

fn list(ui: &mut Ui, port: Rect, cells: &dyn Fn(Rect) -> Vec<(usize, Rect)>) {
    let st = ui.st;
    ui.port = port;
    ui.tall = st.lines.len() as f32 * ROW;
    if st.lines.is_empty() {
        let text = if st.page == Page::Services && st.services.is_none() {
            ui.t("Đang đọc…", "Reading…")
        } else if !st.view.query.is_empty() {
            ui.t("Không có gì khớp.", "Nothing matches.")
        } else if st.page == Page::Past {
            ui.t("Chưa có gì để hiện. Đợi vài giây.", "Nothing yet. Wait a few seconds.")
        } else {
            ui.t("Không có gì.", "Nothing.")
        };
        ui.text(text, port, 13.0, 400, ui.pal.dim, Align::Center);
        return;
    }
    ui.clip(port);
    let from = (st.scroll / ROW).floor().max(0.0) as usize;
    let to = (((st.scroll + port.h) / ROW).ceil().max(0.0) as usize).min(st.lines.len());
    for i in from.min(to)..to {
        let r = rect(port.x, port.y + i as f32 * ROW - st.scroll, (port.w - SCROLL_PAD).max(0.0), ROW);
        line(ui, r, &st.lines[i], i % 2 == 1, &cells(r));
    }
    ui.unclip();
    ui.scrollbar(port, ui.tall, st.scroll);
}

fn line(ui: &mut Ui, r: Rect, l: &Line, odd: bool, cells: &[(usize, Rect)]) {
    let act = Act::Row(l.key.clone());
    let chosen = ui.st.chosen.as_ref() == Some(&l.key);
    let on = processes::ground(ui, r, chosen, odd, &act);
    let all = lines::columns(ui.st.page);
    // Read out whole, because the cells are no places of their own.
    let mut said = l.title.clone();
    for &(i, c) in cells {
        let Some(cell) = i.checked_sub(1).and_then(|i| l.cells.get(i)) else {
            let mut name = c.inset(6.0, 0.0);
            sign(ui, name.cut_left(18.0).center(18.0, 18.0), l);
            name.cut_left(8.0);
            ui.text(&l.title, name, 13.0, 400, on.unwrap_or(ui.pal.text), Align::Left);
            continue;
        };
        said += &format!(", {} {}", ui.t(all[i].vi, all[i].en), cell.text);
        if all[i].right {
            processes::draw_num_cell(ui, c, &cell.text, cell.quiet, cell.heat, on);
        } else {
            ui.text(&cell.text, c.inset(8.0, 0.0), 13.0, 400, on.unwrap_or(if cell.quiet { ui.pal.dim } else { ui.pal.text }), Align::Left);
        }
    }
    ui.spot_as(r, ui::SMALL, act, &said, ui::Role::Item(chosen));
}

fn sign(ui: &mut Ui, r: Rect, l: &Line) {
    match l.sign {
        Sign::File => processes::draw_icon(ui, r, &l.path, &l.title),
        Sign::User => ui.letter(r, &l.title, 1.0),
        Sign::Service => {
            let chosen = ui.st.chosen.as_ref() == Some(&l.key);
            ui.p.icon('\u{E713}', r, 14.0, if chosen { ui.pal.on_accent } else { ui.pal.dim });
        }
    }
}

/// Kept here so that the menu and the buttons agree on what can be done.
pub fn menu_of(st: &crate::state::State, t: &Target) -> Vec<crate::state::Item> {
    use crate::state::Item;
    let single = t.single;
    let mut all = vec![Item::new(st.t("Kết thúc", "End task"), Act::End, true)];
    if single {
        all.push(Item::new(st.t("Kết thúc cả cây tiến trình", "End process tree"), Act::EndTree, true));
        all.push(Item::new(st.t("Đặt mức ưu tiên…", "Set priority…"), Act::PriorityMenu, true));
        let mut e = Item::new(st.t("Chế độ tiết kiệm", "Efficiency mode"), Act::Efficiency, true);
        e.ticked = t.efficient;
        all.push(e);
    }
    all.push(Item::new(st.t("Mở vị trí tệp", "Open file location"), Act::Reveal, !t.path.is_empty()));
    if single && st.page == Page::Processes {
        all.push(Item::new(st.t("Xem trong Chi tiết", "Go to details"), Act::ToDetails, true));
    }
    all
}
