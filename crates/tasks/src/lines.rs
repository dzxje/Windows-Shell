//! The tables of the pages that have one: which columns there are, and what stands in every line.
use crate::state::{Page, RowKey, State};
use std::cmp::Ordering;
use tasks_core::model::{Priority, Proc, Run};
use tasks_core::text::{self, fold, matches};

pub struct Col {
    pub vi: &'static str,
    pub en: &'static str,
    pub width: f32,
    pub right: bool,
    /// Where there is no room the highest goes first. 0 always stays.
    pub drop: u8,
}

const fn col(vi: &'static str, en: &'static str, width: f32, right: bool, drop: u8) -> Col {
    Col { vi, en, width, right, drop }
}

/// The least the first column gets, which takes what the others leave.
pub const NAME: f32 = 170.0;

const DETAILS: [Col; 10] = [
    col("Tên", "Name", NAME, false, 0),
    col("PID", "PID", 60.0, true, 0),
    col("Trạng thái", "Status", 96.0, false, 3),
    col("Người dùng", "User", 88.0, false, 4),
    col("CPU", "CPU", 60.0, true, 0),
    col("Bộ nhớ", "Memory", 84.0, true, 0),
    col("Luồng", "Threads", 60.0, true, 5),
    col("GPU", "GPU", 60.0, true, 6),
    col("Ưu tiên", "Priority", 100.0, false, 2),
    col("Dòng lệnh", "Command line", 300.0, false, 9),
];
const SERVICES: [Col; 4] =
    [col("Tên hiển thị", "Display name", 220.0, false, 0), col("Tên dịch vụ", "Service", 190.0, false, 2), col("PID", "PID", 64.0, true, 1), col("Trạng thái", "Status", 110.0, false, 0)];
const USERS: [Col; 5] = [
    col("Người dùng", "User", NAME, false, 0),
    col("Trạng thái", "Status", 130.0, false, 2),
    col("Tiến trình", "Processes", 90.0, true, 1),
    col("CPU", "CPU", 80.0, true, 0),
    col("Bộ nhớ", "Memory", 100.0, true, 0),
];
const PAST: [Col; 4] = [
    col("Tên", "Name", NAME, false, 0),
    col("Thời gian CPU", "CPU time", 120.0, true, 0),
    col("Đọc và ghi", "Read and written", 130.0, true, 1),
    col("Bộ nhớ cao nhất", "Most memory", 140.0, true, 2),
];

/// Empty for a page without a table.
pub fn columns(page: Page) -> &'static [Col] {
    match page {
        Page::Details => &DETAILS,
        Page::Services => &SERVICES,
        Page::Users => &USERS,
        Page::Past => &PAST,
        Page::Processes | Page::Performance | Page::Startup => &[],
    }
}

/// The columns there is room for, by their place, and how wide the first one is.
pub fn fitting(all: &[Col], width: f32) -> (Vec<usize>, f32) {
    let mut shown: Vec<usize> = (0..all.len()).collect();
    let sum = |s: &[usize]| s.iter().map(|&i| all[i].width).sum::<f32>();
    while sum(&shown) > width {
        let Some(at) = (0..shown.len()).filter(|&k| all[shown[k]].drop > 0).max_by_key(|&k| all[shown[k]].drop) else { break };
        shown.remove(at);
    }
    let rest = width - sum(&shown);
    let first = shown.first().map_or(0.0, |&i| all[i].width);
    (shown, (first + rest).max(0.0))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub text: String,
    /// Nothing worth looking at, such as 0.
    pub quiet: bool,
    /// How warm its ground is, 0..=1.
    pub heat: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    File,
    User,
    Service,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub key: RowKey,
    pub sign: Sign,
    pub title: String,
    /// Where its icon comes from.
    pub path: String,
    /// One for every column but the first.
    pub cells: Vec<Cell>,
}

/// What a line is sorted by.
enum By {
    Text(String),
    Number(f64),
}

fn plain(text: impl Into<String>) -> Cell {
    Cell { text: text.into(), ..Cell::default() }
}
fn number(zero: bool, text: String, heat: f32) -> Cell {
    Cell { text, quiet: zero, heat }
}

pub fn priority(st: &State, p: Priority) -> &'static str {
    match p {
        Priority::Realtime => st.t("Thời gian thực", "Realtime"),
        Priority::High => st.t("Cao", "High"),
        Priority::Above => st.t("Trên thường", "Above normal"),
        Priority::Normal => st.t("Bình thường", "Normal"),
        Priority::Below => st.t("Dưới thường", "Below normal"),
        Priority::Idle => st.t("Thấp", "Low"),
    }
}

fn status(st: &State, p: &Proc) -> &'static str {
    if p.hung {
        st.t("Không đáp", "No answer")
    } else if p.suspended {
        st.t("Tạm ngưng", "Suspended")
    } else {
        st.t("Đang chạy", "Running")
    }
}

fn run(st: &State, r: Run) -> &'static str {
    match r {
        Run::Running => st.t("Đang chạy", "Running"),
        Run::Starting => st.t("Đang mở", "Starting"),
        Run::Stopping => st.t("Đang dừng", "Stopping"),
        Run::Paused => st.t("Tạm dừng", "Paused"),
        Run::Stopped => st.t("Đã dừng", "Stopped"),
    }
}

/// How much of the memory of the computer is a lot for one program.
pub fn memory_heat(st: &State, memory: u64) -> f32 {
    let top = st.reading.memory_total as f32 / 8.0;
    if top > 0.0 {
        memory as f32 / top
    } else {
        0.0
    }
}

/// The lines of the page that is open, sorted and searched through.
pub fn make(st: &State) -> Vec<Line> {
    let l = st.lang;
    let (by, up) = st.sorted(st.page);
    let q = st.view.query.as_str();
    let mut all: Vec<(By, Line)> = match st.page {
        Page::Details => st
            .procs
            .iter()
            .filter(|p| matches(q, &[&p.name, &p.title, &p.id.pid.to_string(), p.command.as_deref().unwrap_or("")]))
            .map(|p| {
                let none = || Cell { text: "\u{2013}".into(), quiet: true, heat: 0.0 };
                let cells = vec![
                    plain(p.id.pid.to_string()),
                    Cell { text: status(st, p).into(), quiet: p.suspended, heat: 0.0 },
                    p.user.as_deref().map_or_else(none, plain),
                    number(p.cpu < 0.05, text::percent(p.cpu, l), p.cpu / 50.0),
                    number(p.memory == 0, text::bytes(p.memory, l), memory_heat(st, p.memory)),
                    plain(text::count(u64::from(p.threads), l)),
                    number(p.gpu < 0.05, text::percent(p.gpu, l), p.gpu / 50.0),
                    plain(priority(st, p.priority)),
                    p.command.as_deref().map_or_else(none, plain),
                ];
                let by = match by {
                    1 => By::Number(p.id.pid.into()),
                    4 => By::Number(p.cpu.into()),
                    5 => By::Number(p.memory as f64),
                    6 => By::Number(p.threads.into()),
                    7 => By::Number(p.gpu.into()),
                    8 => By::Number(p.priority as u8 as f64),
                    2 | 3 | 9 => By::Text(fold(&cells[by - 1].text)),
                    _ => By::Text(fold(&p.name)),
                };
                (by, Line { key: RowKey::Process(p.id), sign: Sign::File, title: p.name.clone(), path: p.path.clone(), cells })
            })
            .collect(),
        Page::Services => st
            .services
            .iter()
            .flatten()
            .filter(|s| matches(q, &[&s.title, &s.name, &s.pid.to_string()]))
            .map(|s| {
                let cells = vec![plain(s.name.clone()), number(s.pid == 0, s.pid.to_string(), 0.0), Cell { text: run(st, s.state).into(), quiet: s.state == Run::Stopped, heat: 0.0 }];
                let by = match by {
                    1 => By::Text(fold(&s.name)),
                    2 => By::Number(s.pid.into()),
                    3 => By::Number(f64::from(4 - s.state as u8)),
                    _ => By::Text(fold(&s.title)),
                };
                (by, Line { key: RowKey::Service(s.name.clone()), sign: Sign::Service, title: s.title.clone(), path: String::new(), cells })
            })
            .collect(),
        Page::Users => st
            .sessions
            .iter()
            .map(|s| {
                let (mut n, mut cpu, mut memory) = (0u32, 0f32, 0u64);
                for p in st.procs.iter().filter(|p| p.session == s.id) {
                    (n, cpu, memory) = (n + 1, cpu + p.cpu, memory + p.memory);
                }
                let state = if s.away { st.t("Đã ngắt kết nối", "Disconnected") } else { st.t("Đang dùng", "Active") };
                let cells = vec![
                    Cell { text: state.into(), quiet: s.away, heat: 0.0 },
                    plain(text::count(n.into(), l)),
                    number(cpu < 0.05, text::percent(cpu.min(100.0), l), cpu / 50.0),
                    number(memory == 0, text::bytes(memory, l), 0.0),
                ];
                let by = match by {
                    1 => By::Number(f64::from(u8::from(!s.away))),
                    2 => By::Number(n.into()),
                    3 => By::Number(cpu.into()),
                    4 => By::Number(memory as f64),
                    _ => By::Text(fold(&s.user)),
                };
                (by, Line { key: RowKey::Session(s.id), sign: Sign::User, title: s.user.clone(), path: String::new(), cells })
            })
            .collect(),
        Page::Past => st
            .past
            .apps()
            .filter(|(_, u)| (u.time > 0 || u.io > 0) && matches(q, &[&u.title]))
            .map(|(key, u)| {
                let secs = u.time / 10_000_000;
                let cells = vec![number(secs == 0, text::uptime(secs, l), 0.0), number(u.io == 0, text::bytes(u.io, l), 0.0), plain(text::bytes(u.memory, l))];
                let by = match by {
                    1 => By::Number(u.time as f64),
                    2 => By::Number(u.io as f64),
                    3 => By::Number(u.memory as f64),
                    _ => By::Text(fold(&u.title)),
                };
                (by, Line { key: RowKey::App(key.clone()), sign: Sign::File, title: u.title.clone(), path: u.path.clone(), cells })
            })
            .collect(),
        Page::Processes | Page::Performance | Page::Startup => vec![],
    };
    // Names from A, numbers from the largest; the other way round the second time. Ties stay where they are.
    all.sort_by(|(a, x), (b, y)| {
        let first = match (a, b) {
            (By::Text(a), By::Text(b)) => a.cmp(b),
            (By::Number(a), By::Number(b)) => b.total_cmp(a),
            _ => Ordering::Equal,
        };
        let first = if up { first.reverse() } else { first };
        first.then_with(|| x.title.cmp(&y.title)).then_with(|| x.key.cmp(&y.key))
    });
    all.into_iter().map(|(_, line)| line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;
    use tasks_core::text::Lang;

    const TABLES: [Page; 4] = [Page::Details, Page::Services, Page::Users, Page::Past];

    #[test]
    fn every_line_has_a_cell_for_every_column() {
        for page in TABLES {
            let st = demo::state(true, Lang::Vi, page);
            assert!(!st.lines.is_empty(), "{page:?}");
            assert!(st.lines.iter().all(|l| l.cells.len() + 1 == columns(page).len()), "{page:?}");
        }
    }

    #[test]
    fn every_column_sorts_both_ways() {
        for page in TABLES {
            let mut st = demo::state(true, Lang::En, page);
            for c in 0..columns(page).len() {
                st.orders.insert(page, (c, false));
                let down = make(&st);
                st.orders.insert(page, (c, true));
                let up = make(&st);
                assert_eq!(down.len(), up.len());
                let text = |l: &Line| if c == 0 { l.title.clone() } else { l.cells[c - 1].text.clone() };
                assert_eq!(text(&down[0]), text(&up[up.len() - 1]), "{page:?} {c}");
            }
        }
    }

    #[test]
    fn columns_give_way_and_the_first_takes_the_rest() {
        for page in TABLES {
            let all = columns(page);
            for w in [400.0, 480.0, 626.0, 720.0, 1000.0, 1600.0] {
                let (shown, first) = fitting(all, w);
                assert_eq!(shown[0], 0);
                let sum = first + shown[1..].iter().map(|&i| all[i].width).sum::<f32>();
                assert!((sum - w).abs() < 0.01 && first >= all[0].width.min(w), "{page:?} {w} {first}");
            }
        }
        // As the window first opens.
        assert_eq!(fitting(&DETAILS, 720.0).0, [0, 1, 2, 3, 4, 5, 6, 8]);
    }
}
