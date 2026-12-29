//! Window chrome: background, title bar, navigation column, active page, toast and confirmation modal.
use crate::state::{Act, Ask, Page};
use crate::ui::Ui;
use smooth_shapes::{rect, Rect};
use tasks_core::text::Lang;
use window::chrome::{self, nav_entry, nav_footer, Question, BAR};

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let area = ui.p.area();
    chrome::background(ui);

    let mut rest = area;
    let title = ui.t("Tác vụ", "Tasks");
    chrome::title_bar(ui, rest.cut_top(BAR), title, st.maximized, !st.inactive, [Act::Minimize, Act::Maximize, Act::Close]);

    let (nav_w, compact) = chrome::nav_width(area.w);
    let entries = chrome::sidebar(ui, rest.cut_left(nav_w), title, compact);
    nav_column(ui, entries, compact);

    let page_r = rect(rest.x + 20.0, rest.y + 8.0, (rest.w - 40.0).max(0.0), (rest.h - 24.0).max(0.0));
    match st.page {
        Page::Processes => super::processes::draw(ui, page_r),
        Page::Performance => super::performance::draw(ui, page_r),
        Page::Startup => super::startup::draw(ui, page_r),
    }

    if let Some(note) = st.note.as_deref() {
        chrome::note(ui, note);
    }
    if let Some(ask) = st.ask.as_ref() {
        draw_ask(ui, ask);
    }
    chrome::focus_ring(ui, st.focus.as_ref());
}

fn nav_column(ui: &mut Ui, mut nav: Rect, compact: bool) {
    let items = [
        (Page::Processes, '\u{E9D9}', ui.t("Tiến trình", "Processes")),
        (Page::Performance, '\u{E9D2}', ui.t("Hiệu năng", "Performance")),
        (Page::Startup, '\u{E7B5}', ui.t("Khởi động", "Startup apps")),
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
    let yes = ui.t("Kết thúc", "End");
    let no = ui.t("Hủy", "Cancel");
    chrome::question(ui, Question { head: &head, body, yes: (yes, Act::Confirm), no: (no, Act::Cancel), stay: Act::Stay, danger: true, width: 420.0 });
}
