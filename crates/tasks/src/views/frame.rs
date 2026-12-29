//! Window chrome: background, title bar, navigation column, active page, toast and confirmation modal.
use super::over;
use crate::lines;
use crate::state::{Act, Ask, Page, Todo};
use crate::ui::Ui;
use smooth_shapes::Rect;
use tasks_core::model::{Priority, Verb};
use tasks_core::text::Lang;
use window::chrome::{self, nav_entry, nav_footer, Question};

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let area = ui.p.area();
    chrome::background(ui);

    chrome::title_bar(ui, st.maximized, !st.inactive, [Act::Minimize, Act::Maximize, Act::Close]);
    let title = ui.t("Tác vụ", "Tasks");
    let entries = chrome::sidebar(ui, title);
    nav_column(ui, entries, chrome::nav_width(area.w).1);

    let (head, page) = chrome::page_room(area);
    match st.page {
        Page::Processes => super::processes::draw(ui, head, page),
        Page::Performance => super::performance::draw(ui, head, page),
        Page::Startup => super::startup::draw(ui, head, page),
        Page::Details | Page::Services | Page::Users | Page::Past => super::table::draw(ui, head, page),
    }

    if let Some(note) = st.note.as_deref() {
        chrome::note(ui, note);
    }
    if let Some(ask) = st.ask.as_ref() {
        draw_ask(ui, ask);
    }
    if let Some(m) = st.menu.as_ref() {
        over::menu(ui, m);
    }
    if let Some(b) = st.run.as_ref() {
        over::run(ui, b);
    }
    chrome::focus_ring(ui, st.focus.as_ref());
}

fn nav_column(ui: &mut Ui, mut nav: Rect, compact: bool) {
    let items = [
        (Page::Processes, '\u{E9D9}', ui.t("Tiến trình", "Processes")),
        (Page::Performance, '\u{E9D2}', ui.t("Hiệu năng", "Performance")),
        (Page::Past, '\u{E81C}', ui.t("Lịch sử ứng dụng", "App history")),
        (Page::Startup, '\u{E7B5}', ui.t("Khởi động", "Startup apps")),
        (Page::Users, '\u{E716}', ui.t("Người dùng", "Users")),
        (Page::Details, '\u{E8FD}', ui.t("Chi tiết", "Details")),
        (Page::Services, '\u{E713}', ui.t("Dịch vụ", "Services")),
    ];
    for (i, (page, icon, label)) in items.into_iter().enumerate() {
        if i > 0 {
            nav.cut_top(2.0);
        }
        let r = nav.cut_top(34.0);
        let active = ui.st.page == page;
        nav_entry(ui, r, icon, label, Act::Page(page), active, compact);
    }

    let lang_r = nav.cut_bottom(34.0);
    if !ui.st.elevated {
        nav.cut_bottom(2.0);
        let elev_r = nav.cut_bottom(34.0);
        let elev_label = ui.t("Chạy với quyền quản trị", "Run as administrator");
        nav_footer(ui, elev_r, '\u{E7EF}', elev_label, Act::Elevate, compact);
    }
    let lang_label = ui.t("English", "Tiếng Việt");
    nav_footer(ui, lang_r, '\u{E774}', lang_label, Act::Language, compact);
}

fn draw_ask(ui: &mut Ui, ask: &Ask) {
    let vi = ui.st.lang == Lang::Vi;
    let n = ask.ids.len();
    let danger = !matches!(ask.todo, Todo::Service(..));
    let (head, body, yes) = match &ask.todo {
        Todo::End | Todo::Tree => {
            let head = match (ask.todo == Todo::Tree, vi) {
                (false, true) => format!("Kết thúc {}?", ask.title),
                (false, false) => format!("End {}?", ask.title),
                (true, true) => format!("Kết thúc cả cây {}?", ask.title),
                (true, false) => format!("End the tree of {}?", ask.title),
            };
            let body = if ask.critical {
                ui.t("Windows cần tiến trình này. Máy sẽ dừng ngay lập tức và bạn mất những gì chưa lưu.", "Windows needs this process. The computer stops at once and you lose what was not saved.")
                    .to_string()
            } else if ask.system {
                ui.t("Có tiến trình thuộc về Windows. Kết thúc nó có thể làm một phần của Windows ngừng chạy.", "This belongs to Windows. Ending it can stop a part of Windows.").to_string()
            } else if vi {
                if n == 1 {
                    "Tiến trình này sẽ kết thúc. Những gì chưa lưu trong đó sẽ mất.".into()
                } else {
                    format!("{n} tiến trình sẽ kết thúc cùng lúc. Những gì chưa lưu trong đó sẽ mất.")
                }
            } else {
                if n == 1 {
                    "This process ends. What is not saved in it is lost.".into()
                } else {
                    format!("{n} processes end at once. What is not saved in them is lost.")
                }
            };
            (head, body, ui.t("Kết thúc", "End"))
        }
        Todo::Priority(p) => {
            let word = lines::priority(ui.st, *p).to_lowercase();
            let head = if vi { format!("Đổi mức ưu tiên thành {word}?") } else { format!("Change the priority to {word}?") };
            let body = if *p == Priority::Realtime {
                ui.t("Tiến trình này sẽ chạy trước cả Windows. Chuột và bàn phím có thể đứng cho tới khi nó xong.", "It will run before Windows itself. Mouse and keyboard may stop until it is done.")
            } else {
                ui.t("Tiến trình này thuộc về Windows. Đổi mức ưu tiên có thể làm máy chạy không ổn định.", "This process belongs to Windows. Another priority can make the computer unsteady.")
            };
            (head, format!("{}. {body}", ask.title), ui.t("Đổi", "Change"))
        }
        Todo::Service(verb, ..) => {
            let head = match (verb, vi) {
                (Verb::Restart, true) => format!("Chạy lại {}?", ask.title),
                (Verb::Restart, false) => format!("Restart {}?", ask.title),
                (_, true) => format!("Dừng {}?", ask.title),
                (_, false) => format!("Stop {}?", ask.title),
            };
            let body = ui.t("Những chương trình đang dùng dịch vụ này có thể ngừng hoạt động cho tới khi nó chạy lại.", "Programs that use this service may stop working until it runs again.");
            (head, body.to_string(), if *verb == Verb::Restart { ui.t("Chạy lại", "Restart") } else { ui.t("Dừng", "Stop") })
        }
    };
    let no = ui.t("Hủy", "Cancel");
    chrome::question(ui, Question { head: &head, body: &body, yes: (yes, Act::Confirm), no: (no, Act::Cancel), stay: Act::Stay, danger, width: 440.0 });
}
