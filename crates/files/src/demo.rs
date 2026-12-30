//! Invented folders, for the pictures and the tests. Nothing here touches the disk.
use crate::look::{Config, Look};
use crate::os::places::{Drive, DriveKind, Place as Known};
use crate::state::State;
use files_core::entry::{Entry, Flags};
use files_core::path::Place;
use files_core::sort::{Key, Order};
use files_core::text::{days_from_civil, Lang, DAY};

/// A time on the user's clock, as the seconds in UTC that a file would carry.
fn at(month: u32, day: u32, hour: i64, minute: i64) -> i64 {
    let year = if month == 12 { 2026 } else { 2027 };
    let here = days_from_civil(year, month, day) * DAY + hour * 3600 + minute * 60;
    here - (crate::look::local(here) - here)
}

fn entry(name: &str, size: u64, modified: i64) -> Entry {
    Entry { name: name.into(), flags: Flags { dir: size == 0, ..Flags::default() }, size, modified, created: modified }
}

/// The invented names in English.
const ENGLISH: [(&str, &str); 15] = [
    ("Bộ cài", "Installers"),
    ("Báo cáo quý 4.pdf", "Report Q4.pdf"),
    ("Ảnh chụp màn hình 31-12.png", "Screenshot 31-12.png"),
    ("Demo thanh tác vụ.mp4", "Taskbar demo.mp4"),
    ("Ngân sách 2027.xlsx", "Budget 2027.xlsx"),
    ("Hình nền tím.jpg", "Purple wallpaper.jpg"),
    ("Hóa đơn điện tháng 12.pdf", "Electricity bill December.pdf"),
    ("Tài liệu dự án", "Project papers"),
    ("Kế hoạch ra mắt.docx", "Launch plan.docx"),
    ("Bộ biểu tượng.zip", "Icon set.zip"),
    ("Nhạc nền giới thiệu.mp3", "Intro music.mp3"),
    ("Thuyết trình nhóm.pptx", "Team presentation.pptx"),
    ("Ghi chú cuộc họp.txt", "Meeting notes.txt"),
    ("Dữ liệu", "Data"),
    ("Ảnh 2026", "Photos 2026"),
];

/// An invented name in the language of the picture.
pub fn named(lang: Lang, name: &str) -> &str {
    ENGLISH.iter().find(|e| lang == Lang::En && e.0 == name).map_or(name, |e| e.1)
}

fn downloads(lang: Lang) -> Vec<Entry> {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * KB;
    let say = |n: &'static str| named(lang, n);
    vec![
        entry(say("Bộ cài"), 0, at(12, 31, 14, 5)),
        entry(say("Báo cáo quý 4.pdf"), 2 * MB + 420 * KB, at(12, 31, 13, 42)),
        entry(say("Ảnh chụp màn hình 31-12.png"), MB + 820 * KB, at(12, 31, 11, 20)),
        entry(say("Demo thanh tác vụ.mp4"), 44 * MB, at(12, 31, 10, 18)),
        entry(say("Ngân sách 2027.xlsx"), 86 * KB, at(12, 31, 9, 30)),
        entry(say("viewer-1.4.2-x64.exe"), 6 * MB + 310 * KB, at(12, 31, 8, 42)),
        entry(say("Hình nền tím.jpg"), 3 * MB + 110 * KB, at(12, 30, 22, 10)),
        entry(say("Hóa đơn điện tháng 12.pdf"), 217 * KB, at(12, 29, 17, 4)),
        entry(say("Tài liệu dự án"), 0, at(12, 28, 15, 0)),
        entry(say("Kế hoạch ra mắt.docx"), 365 * KB, at(12, 28, 10, 12)),
        entry(say("Bộ biểu tượng.zip"), 18 * MB + 720 * KB, at(12, 22, 16, 45)),
        entry(say("Nhạc nền giới thiệu.mp3"), 4 * MB + 920 * KB, at(12, 18, 9, 2)),
        entry(say("Thuyết trình nhóm.pptx"), 12 * MB + 520 * KB, at(12, 11, 14, 30)),
        entry(say("Ghi chú cuộc họp.txt"), 6 * KB, at(12, 4, 11, 0)),
    ]
}

/// The state of a window in Downloads, as in the design.
pub fn state(lang: Lang, look: Look, size: (f32, f32)) -> State {
    let home = r"C:\Users\Minh";
    let dir = format!(r"{home}\Downloads");
    let config = Config { lang, ..Config::default() };
    let mut st = State::new(Place::Dir(dir.clone()), config, look);
    st.size = size;
    st.now = days_from_civil(2026, 12, 31) * DAY + 15 * 3600;
    let known = [
        (Known::Profile, ""),
        (Known::Desktop, r"\Desktop"),
        (Known::Downloads, r"\Downloads"),
        (Known::Documents, r"\Documents"),
        (Known::Pictures, r"\Pictures"),
        (Known::Music, r"\Music"),
        (Known::Videos, r"\Videos"),
        (Known::OneDrive, r"\OneDrive"),
    ];
    st.known = known.into_iter().map(|(k, p)| (k, format!("{home}{p}"))).collect();
    let gb = 1u64 << 30;
    let drive = |root: &str, label: &str, total: u64, free: u64| Drive { root: root.into(), kind: DriveKind::Fixed, label: label.into(), total: Some(total * gb), free: Some(free * gb) };
    st.drives = vec![drive(r"C:\", "Windows", 476, 86), drive(r"D:\", named(lang, "Dữ liệu"), 931, 549)];
    for path in [format!(r"{home}\Projects\Windows-Shell"), format!(r"{home}\Pictures\{}", named(lang, "Ảnh 2026"))] {
        st.tabs.open(Place::Dir(path), false);
        st.folders.push(Default::default());
    }
    st.tabs.active_mut().order = Order { key: Key::Modified, down: true, folders_first: false };
    st.folder_mut().set_entries(downloads(lang));
    st.arrange(true);
    st
}

/// Selects these names, the last one focused.
pub fn select(st: &mut State, names: &[&str]) {
    let f = st.folder_mut();
    let keys = std::mem::take(&mut f.keys);
    f.sel.clear();
    for name in names {
        if let Some(row) = keys.iter().position(|k| k == name) {
            f.sel.click(&keys, row, files_core::select::Mods { ctrl: true, shift: false });
        }
    }
    f.keys = keys;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Act;

    fn st() -> State {
        state(Lang::Vi, Look::default(), (1180.0, 720.0))
    }

    #[test]
    fn downloads_are_newest_first_and_grouped() {
        let st = st();
        assert_eq!(st.folder().keys[0], "Bộ cài");
        assert!(st.folder().groups.len() > 1);
        assert_eq!(st.path_of(1).unwrap(), r"C:\Users\Minh\Downloads\Báo cáo quý 4.pdf");
        assert_eq!(st.title(st.place()), "Tải xuống");
    }

    #[test]
    fn the_menu_follows_the_selection() {
        let mut st = st();
        let acts = |st: &State| crate::menus::context(st, false).into_iter().map(|i| i.act).collect::<Vec<_>>();
        let none = crate::menus::context(&st, false);
        assert!(none[0].act == Act::Paste && none[0].off);
        select(&mut st, &["Bộ biểu tượng.zip"]);
        assert!(acts(&st).contains(&Act::Unzip) && acts(&st).contains(&Act::Rename));
        select(&mut st, &["Tài liệu dự án"]);
        assert!(acts(&st).contains(&Act::OpenTab) && !acts(&st).contains(&Act::OpenWith));
        select(&mut st, &["Báo cáo quý 4.pdf", "Ghi chú cuộc họp.txt"]);
        assert_eq!(st.folder().selected().len(), 2);
        assert!(!acts(&st).contains(&Act::Rename));
    }

    #[test]
    fn filtering_ignores_accents_and_keeps_the_selection_that_shows() {
        let mut st = st();
        select(&mut st, &["Báo cáo quý 4.pdf", "Ghi chú cuộc họp.txt"]);
        st.folder_mut().query = smooth_core::edit::TextBox::new("bao cao");
        st.arrange(false);
        assert_eq!(st.folder().keys, ["Báo cáo quý 4.pdf"]);
        assert_eq!(st.folder().selected(), [0]);
    }
}
