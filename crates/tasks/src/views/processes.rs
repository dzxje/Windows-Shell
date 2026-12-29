//! Processes page: search, row actions, sortable column headers and a scrolling process list.
use crate::state::{self, Act};
use crate::ui::{self, Ui};
use smooth_compose::Align;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use tasks_core::list::{Role, Row, Sort};
use tasks_core::model::Kind;
use tasks_core::text;
use window::chrome;

const BAR_H: f32 = 30.0;
const COL_HEAD_H: f32 = 28.0;
const COL_TOTAL_H: f32 = 18.0;
pub const ROW: f32 = 32.0;
const SECTION_H: f32 = 36.0;
const CPU_W: f32 = 84.0;
const MEM_W: f32 = 96.0;
const DISK_W: f32 = 96.0;
const DISK_MIN_W: f32 = 560.0;
const SCROLL_PAD: f32 = 8.0;
const DISK_HEAT_TOP: f32 = 50.0 * 1024.0 * 1024.0;

#[derive(Clone, Copy)]
struct Cols {
    name: Rect,
    cpu: Rect,
    mem: Rect,
    disk: Option<Rect>,
}

fn split_cols(mut r: Rect, show_disk: bool) -> Cols {
    r.cut_right(SCROLL_PAD);
    let disk = show_disk.then(|| r.cut_right(DISK_W));
    let mem = r.cut_right(MEM_W);
    let cpu = r.cut_right(CPU_W);
    Cols { name: r, cpu, mem, disk }
}

pub fn draw(ui: &mut Ui, head: Rect, mut r: Rect) {
    let show_disk = r.w >= DISK_MIN_W;
    draw_head(ui, head);
    draw_actions(ui, r.cut_top(BAR_H));
    r.cut_top(10.0);
    draw_headers(ui, r.cut_top(COL_HEAD_H + COL_TOTAL_H), show_disk);
    ui.hairline(r.x, r.y + 2.0, r.w);
    r.cut_top(6.0);
    draw_list(ui, r, show_disk);
}

fn draw_head(ui: &mut Ui, mut head: Rect) {
    let title = ui.t("Tiến trình", "Processes");
    let title_w = ui.p.measure(title, 20.0, 600).ceil() + 1.0;
    let search_w = (head.w - title_w - 16.0).clamp(0.0, 240.0);
    let title_r = head.cut_left(title_w.min(head.w));
    chrome::heading(ui, title_r, title);

    if search_w < 80.0 {
        return;
    }
    let search_r = rect(head.right() - search_w, head.cy() - 15.0, search_w, 30.0);
    ui.p.fill(search_r, ui::SMALL, ui.pal.well);
    if ui.st.typing {
        ui.p.stroke(search_r, ui::SMALL, 1.5, ui.pal.accent);
    } else if ui.st.look.contrast {
        ui.p.stroke(search_r, ui::SMALL, 1.0, ui.pal.line);
    }
    ui.glow(search_r, ui::SMALL, &Act::Search);
    let placeholder = ui.t("Tìm tiến trình", "Search");
    ui.spot_as(search_r, ui::SMALL, Act::Search, placeholder, ui::Role::Edit);

    let mut inner = search_r;
    inner.cut_left(10.0);
    let icon_r = inner.cut_left(16.0);
    ui.p.icon('\u{E721}', icon_r, 13.0, ui.pal.dim);
    inner.cut_left(8.0);

    let st = ui.st;
    let query = st.view.query.as_str();
    if !query.is_empty() {
        let clear_r = inner.cut_right(30.0).center(24.0, 24.0);
        ui.glow(clear_r, 6.0, &Act::ClearSearch);
        ui.p.icon('\u{E711}', clear_r, 10.0, ui.pal.dim);
        let clear_name = ui.t("Xóa tìm kiếm", "Clear search");
        ui.spot(clear_r, 6.0, Act::ClearSearch, clear_name);
    } else {
        inner.cut_right(10.0);
    }

    let caret_pad = if st.typing { 3.0 } else { 0.0 };
    let text_w = (inner.w - caret_pad).max(0.0);
    let text_r = rect(inner.x, inner.y, text_w, inner.h);
    let caret_x = if query.is_empty() {
        ui.text(placeholder, text_r, 13.0, 400, ui.pal.dim, Align::Left);
        text_r.x
    } else {
        let qw = ui.p.measure(query, 13.0, 400);
        if qw <= text_w {
            ui.text(query, text_r, 13.0, 400, ui.pal.text, Align::Left);
            text_r.x + qw + 1.0
        } else {
            // Clip the left overflow so the trailing part of a long query stays visible.
            ui.p.clip(text_r);
            let shifted = rect(text_r.right() - qw - 1.0, text_r.y, qw + 2.0, text_r.h);
            ui.text(query, shifted, 13.0, 400, ui.pal.text, Align::Left);
            ui.p.unclip();
            text_r.right() + 1.0
        }
    };
    if st.typing {
        ui.p.fill(rect(caret_x, inner.cy() - 8.0, 1.5, 16.0), 0.75, ui.pal.text);
    }
}

fn draw_actions(ui: &mut Ui, mut bar: Rect) {
    let st = ui.st;
    let sel = st.row();
    let can_end = sel.is_some();
    let can_eff = sel.is_some_and(|row| matches!(row.role, Role::Process));
    let is_eff = can_eff && sel.is_some_and(|row| row.efficient);
    let can_reveal = sel.is_some_and(|row| !row.path.is_empty());

    let end_label = ui.t("Kết thúc", "End task");
    let eff_label = ui.t("Tiết kiệm", "Efficiency");
    let reveal_label = ui.t("Mở vị trí", "Open location");
    let flat_label = ui.t("Phẳng", "Flat list");

    let left =
        [(Some('\u{E711}'), end_label, Act::End, false, can_end), (Some('\u{E8BE}'), eff_label, Act::Efficiency, is_eff, can_eff), (Some('\u{E838}'), reveal_label, Act::Reveal, false, can_reveal)];
    for (icon, label, act, on, able) in left {
        let w = ui.button_width(label, icon.is_some());
        if w > bar.w {
            break;
        }
        let r = bar.cut_left(w);
        ui.toggle(r, icon, label, act, on, able);
        bar.cut_left(8.0);
    }

    let flat_icon = st.view.flat.then_some('\u{E73E}');
    let flat_w = ui.button_width(flat_label, flat_icon.is_some());
    if bar.w >= flat_w {
        let flat_r = bar.cut_right(flat_w);
        ui.toggle(flat_r, flat_icon, flat_label, Act::Flat, st.view.flat, true);
    }
}

fn draw_headers(ui: &mut Ui, r: Rect, show_disk: bool) {
    let st = ui.st;
    let cols = split_cols(r, show_disk);
    let name_label = ui.t("Tên", "Name");
    let cpu_label = ui.t("CPU", "CPU");
    let mem_label = ui.t("Bộ nhớ", "Memory");
    let disk_label = ui.t("Ổ đĩa", "Disk");

    draw_sort_head(ui, cols.name, Sort::Name, name_label, None, Align::Left);

    let cpu_tot = text::percent(st.reading.cpu, st.lang);
    draw_sort_head(ui, cols.cpu, Sort::Cpu, cpu_label, Some(&cpu_tot), Align::Right);

    let mem_pct = if st.reading.memory_total > 0 { st.reading.memory_used as f32 / st.reading.memory_total as f32 * 100.0 } else { 0.0 };
    let mem_tot = text::percent(mem_pct, st.lang);
    draw_sort_head(ui, cols.mem, Sort::Memory, mem_label, Some(&mem_tot), Align::Right);

    if let Some(disk_col) = cols.disk {
        let disk_sum = st.procs.iter().fold(0u64, |acc, p| acc.saturating_add(p.disk));
        let disk_tot = text::rate(disk_sum, st.lang);
        draw_sort_head(ui, disk_col, Sort::Disk, disk_label, Some(&disk_tot), Align::Right);
    }
}

fn draw_sort_head(ui: &mut Ui, mut r: Rect, sort: Sort, label: &str, total: Option<&str>, align: Align) {
    let full = r;
    let active = ui.st.view.sort == sort;
    let act = Act::Sort(sort);
    ui.glow(full, 6.0, &act);

    let top = r.cut_top(COL_HEAD_H);
    let ink = if active { ui.pal.text } else { ui.pal.dim };
    let weight = if active { 500 } else { 400 };
    let arrow = if ui.st.view.ascending { '\u{E70E}' } else { '\u{E70D}' };

    let inner = top.inset(8.0, 0.0);
    ui.text(label, inner, 12.0, weight, ink, align);
    if active {
        let lw = ui.p.measure(label, 12.0, weight);
        let arrow_x = match align {
            Align::Right => (inner.right() - lw - 14.0).max(inner.x),
            Align::Left | Align::Center => (inner.x + lw + 4.0).min(inner.right() - 10.0),
        };
        ui.p.icon(arrow, rect(arrow_x, top.y, 10.0, top.h), 8.0, ink);
    }

    if let Some(tot) = total {
        ui.text(tot, r.inset(8.0, 0.0), 11.0, 400, ui.pal.dim, Align::Right);
    }
    ui.spot(full, 6.0, act, label);
}

fn row_height(row: &Row) -> f32 {
    if matches!(row.role, Role::Section(_)) {
        SECTION_H
    } else {
        ROW
    }
}

/// Top and height of a row in the scrolled content.
pub fn place(rows: &[Row], index: usize) -> (f32, f32) {
    (rows[..index].iter().map(row_height).sum(), row_height(&rows[index]))
}

fn section_count(rows: &[Row], idx: usize) -> usize {
    if !rows[idx].ids.is_empty() {
        return rows[idx].ids.len();
    }
    rows[idx + 1..].iter().take_while(|r| !matches!(r.role, Role::Section(_))).filter(|r| r.depth == 0).map(|r| r.ids.len()).sum()
}

fn heat_alpha(frac: f32) -> Option<f32> {
    (frac >= 0.12).then(|| frac.clamp(0.0, 1.0) * 0.22)
}

fn draw_list(ui: &mut Ui, port: Rect, show_disk: bool) {
    ui.port = port;
    let st = ui.st;
    if st.rows.is_empty() {
        ui.tall = 0.0;
        let empty = ui.t("Không có tiến trình nào khớp.", "Nothing matches.");
        ui.text(empty, port, 13.0, 400, ui.pal.dim, Align::Center);
        return;
    }

    ui.tall = st.rows.iter().map(row_height).sum();

    ui.clip(port);
    let mut y = port.y - st.scroll;
    let mut section = 0;
    for (idx, row) in st.rows.iter().enumerate() {
        let h = row_height(row);
        if matches!(row.role, Role::Section(_)) {
            section = idx + 1;
        }
        if y + h > port.y && y < port.bottom() {
            let row_r = rect(port.x, y, port.w, h);
            match &row.role {
                Role::Section(kind) => draw_section(ui, row_r, *kind, section_count(&st.rows, idx)),
                Role::Group { .. } | Role::Process => draw_row(ui, row_r, row, show_disk, (idx - section.min(idx)) % 2 == 1),
            }
        }
        y += h;
        if y >= port.bottom() {
            break;
        }
    }
    ui.unclip();

    if ui.tall > port.h && port.h > 0.0 {
        let max_scroll = (ui.tall - port.h).max(1.0);
        let thumb_h = (port.h * (port.h / ui.tall)).clamp(24.0_f32.min(port.h), port.h);
        let travel = (port.h - thumb_h).max(0.0);
        let frac = (st.scroll / max_scroll).clamp(0.0, 1.0);
        let bar = rect(port.right() - 3.0, port.y + travel * frac, 3.0, thumb_h);
        let col = if st.look.contrast { ui.pal.line } else { ui.pal.faint };
        ui.p.fill(bar, 1.5, col);
    }
}

fn draw_section(ui: &Ui, r: Rect, kind: Kind, count: usize) {
    let label = match kind {
        Kind::App => ui.t("Ứng dụng", "Apps"),
        Kind::Background => ui.t("Chạy nền", "Background"),
        Kind::Windows => ui.t("Windows", "Windows"),
    };
    let mut inner = rect(r.x + 8.0, r.y + 10.0, (r.w - SCROLL_PAD - 16.0).max(0.0), r.h - 12.0);
    let lw = (ui.p.measure(label, 12.0, 500).ceil() + 1.0).min(inner.w);
    ui.text(label, inner.cut_left(lw), 12.0, 500, ui.pal.dim, Align::Left);
    inner.cut_left(8.0);
    if inner.w > 8.0 {
        let num = text::count(count as u64, ui.st.lang);
        ui.text(&num, inner, 12.0, 400, ui.pal.dim, Align::Left);
    }
}

fn draw_row(ui: &mut Ui, r: Rect, row: &Row, show_disk: bool, odd: bool) {
    let st = ui.st;
    let bg = rect(r.x, r.y, (r.w - SCROLL_PAD).max(0.0), r.h);
    let row_key = state::key(row);
    let selected = row_key.is_some() && st.chosen == row_key;
    let act = row_key.map(Act::Row);

    let on = selected.then(|| ui.picked(bg, ui::SMALL));
    if !selected {
        if odd {
            ui.p.fill(bg, ui::SMALL, ui.pal.text.alpha(0.045));
        }
        if let Some(a) = &act {
            ui.glow(bg, ui::SMALL, a);
        }
    }
    if let Some(a) = act {
        let spot_name = match &row.role {
            Role::Group { .. } => format!("{} ×{}", row.title, row.ids.len()),
            Role::Process | Role::Section(_) => row.title.clone(),
        };
        ui.spot_as(bg, ui::SMALL, a, &spot_name, ui::Role::Item(selected));
    }

    let cols = split_cols(r, show_disk);
    draw_name_cell(ui, cols.name, row, on);

    let cpu_text = text::percent(row.cpu, st.lang);
    draw_num_cell(ui, cols.cpu, &cpu_text, row.cpu < 0.05, row.cpu / 50.0, on);

    let mem_top = st.reading.memory_total as f32 / 8.0;
    let mem_frac = if mem_top > 0.0 { row.memory as f32 / mem_top } else { 0.0 };
    let mem_text = text::bytes(row.memory, st.lang);
    draw_num_cell(ui, cols.mem, &mem_text, row.memory == 0, mem_frac, on);

    if let Some(disk_col) = cols.disk {
        let disk_text = text::rate(row.disk, st.lang);
        draw_num_cell(ui, disk_col, &disk_text, row.disk == 0, row.disk as f32 / DISK_HEAT_TOP, on);
    }
}

/// `on` is the colour of what is written on a chosen row.
fn draw_name_cell(ui: &mut Ui, mut left: Rect, row: &Row, on: Option<Color>) {
    let st = ui.st;
    let ink = on.unwrap_or(ui.pal.text);
    let quiet = on.unwrap_or(ui.pal.dim);
    left.cut_left(6.0);
    if row.depth > 0 {
        left.cut_left(f32::from(row.depth) * 20.0);
    }

    if let Role::Group { key, open } = &row.role {
        if left.w >= 24.0 {
            let chev = left.cut_left(24.0);
            let toggle = Act::Toggle(key.clone());
            ui.glow(chev.inset(2.0, 4.0), 6.0, &toggle);
            ui.p.icon(if *open { '\u{E70D}' } else { '\u{E76C}' }, chev, 10.0, quiet);
            let verb = if *open { ui.t("Thu gọn", "Collapse") } else { ui.t("Mở rộng", "Expand") };
            let name = format!("{verb} {}", row.title);
            ui.spot(chev, 6.0, toggle, &name);
        }
    } else if !st.view.flat {
        // Reserve the chevron width so top-level processes line up with groups.
        left.cut_left(24.0);
    }

    if left.w >= 18.0 {
        let icon_r = left.cut_left(18.0).center(18.0, 18.0);
        match st.icons.get(&row.path) {
            Some(Some(bmp)) => ui.p.image_fit(bmp, icon_r, 1.0),
            Some(None) => ui.letter(icon_r, &row.title, 1.0),
            None => {
                if !row.path.is_empty() && !ui.wanted.contains(&row.path) {
                    ui.wanted.push(row.path.clone());
                }
                ui.p.icon('\u{E7C3}', icon_r, 15.0, ui.pal.faint);
            }
        }
        left.cut_left(8.0);
    }

    left.cut_right(8.0);
    if left.w <= 0.0 {
        return;
    }

    let count = matches!(row.role, Role::Group { .. }).then(|| format!("×{}", row.ids.len()));
    let count_w = count.as_deref().map_or(0.0, |s| ui.p.measure(s, 12.0, 400).ceil() + 7.0);
    let leaf_w = if row.efficient { 20.0 } else { 0.0 };
    let suffix_w = count_w + leaf_w;

    if suffix_w > 0.0 && left.w > suffix_w + 40.0 {
        let max_title = left.w - suffix_w;
        let tw = (ui.p.measure(&row.title, 13.0, 400).ceil() + 1.0).min(max_title);
        ui.text(&row.title, left.cut_left(tw), 13.0, 400, ink, Align::Left);
        if let Some(c) = count.as_deref() {
            left.cut_left(6.0);
            ui.text(c, left.cut_left(count_w - 6.0), 12.0, 400, quiet, Align::Left);
        }
        if row.efficient {
            left.cut_left(4.0);
            ui.p.icon('\u{E8BE}', left.cut_left(16.0), 13.0, on.unwrap_or(ui.pal.good));
        }
    } else {
        ui.text(&row.title, left, 13.0, 400, ink, Align::Left);
    }
}

fn draw_num_cell(ui: &Ui, r: Rect, value: &str, zero: bool, frac: f32, on: Option<Color>) {
    if let Some(alpha) = heat_alpha(frac).filter(|_| on.is_none()) {
        ui.p.fill(r.inset(2.0, 2.0), 6.0, ui.pal.accent.alpha(alpha));
    }
    // A column full of zeros hides the numbers that matter.
    let value = if zero { "\u{2013}" } else { value };
    let ink = on.unwrap_or(if zero { ui.pal.faint } else { ui.pal.text });
    ui.text(value, r.inset(8.0, 0.0), 13.0, 400, ink, Align::Right);
}
