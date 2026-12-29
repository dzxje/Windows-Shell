//! What a page consists of: headings and rows, each with at most one kind of control. Painting, keyboard, search and
//! screen readers all work from this one list.
use crate::catalog::{self, Page, GROUPS, LINKS};
use crate::facts::{Facts, Program};
use crate::search;
use files_core::text::{free_space, size, Lang};
use takeover::Status;

/// Everything a click or a key can mean.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Page(Page),
    Search,
    ClearSearch,
    /// Go to the setting with this key.
    Jump(&'static str),
    /// The other language.
    Language,
    /// This language.
    English(bool),
    ShellStart,
    ShellQuit,
    ShellSettings,
    ShellAutostart(bool),
    OpenFiles,
    OpenTasks,
    /// Switching on asks first.
    Default(bool),
    /// Win+E opens Tệp.
    WinE(bool),
    Restore,
    View {
        grid: bool,
    },
    Details(bool),
    Hidden(bool),
    FilesEnglish(bool),
    AppsDark(bool),
    SystemDark(bool),
    Transparency(bool),
    /// Round buttons on the windows of every program.
    Buttons(bool),
    /// No program keeps its own any more.
    ButtonsAll,
    Mute(bool),
    /// The slider itself.
    Volume,
    /// Percent louder or quieter.
    VolumeStep(i8),
    Device(String),
    /// A page of the Settings of Windows.
    Link(&'static str),
    Source,
    Uninstall,
    Confirm,
    Cancel,
    /// A place that takes the click and does nothing.
    Stay,
    /// A block that is only read, by its number.
    Read(usize),
    Minimize,
    Maximize,
    Close,
}

impl Act {
    /// What the same control does once it has moved: the other position of a switch, or Quit where Start was. So the
    /// keyboard can stay on it.
    pub fn flipped(&self) -> Option<Act> {
        Some(match *self {
            Act::ShellStart => Act::ShellQuit,
            Act::ShellQuit => Act::ShellStart,
            Act::ShellAutostart(on) => Act::ShellAutostart(!on),
            Act::Default(on) => Act::Default(!on),
            Act::WinE(on) => Act::WinE(!on),
            Act::Details(on) => Act::Details(!on),
            Act::Hidden(on) => Act::Hidden(!on),
            Act::AppsDark(on) => Act::AppsDark(!on),
            Act::SystemDark(on) => Act::SystemDark(!on),
            Act::Transparency(on) => Act::Transparency(!on),
            Act::Buttons(on) => Act::Buttons(!on),
            Act::Mute(on) => Act::Mute(!on),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub label: String,
    pub act: Act,
    pub able: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub label: String,
    pub act: Act,
    pub chosen: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    None,
    Value(String),
    Button(Button),
    Switch {
        on: bool,
        able: bool,
        act: Act,
    },
    /// Side by side, one of them chosen.
    Segments(Vec<Choice>),
    /// From 0 to 1, with a button on either side.
    Slider {
        value: f32,
        able: bool,
    },
    /// The whole row is one of several.
    Radio {
        chosen: bool,
        act: Act,
    },
    /// The whole row leads somewhere.
    Link(Act),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// What the search jumps to.
    pub key: Option<&'static str>,
    pub title: String,
    pub sub: String,
    pub control: Control,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(String),
    Row(Row),
    Note(String),
}

/// The room above a block, under the one before it. The rows of a section touch, as they share a box; sections are far
/// apart.
pub fn gap(before: Option<&Block>, this: &Block) -> f32 {
    match (before, this) {
        (None, _) => 0.0,
        (_, Block::Heading(_)) => 24.0,
        (Some(Block::Row(_)), Block::Row(_)) | (Some(Block::Heading(_)), _) => 0.0,
        _ => 8.0,
    }
}

/// The runs of rows that lie together in one box.
pub fn boxes(blocks: &[Block]) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = vec![];
    for (i, _) in blocks.iter().enumerate().filter(|(_, b)| matches!(b, Block::Row(_))) {
        match out.last_mut() {
            Some(run) if run.end == i => run.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

impl Row {
    /// What this row can do, in the order Tab takes it.
    pub fn acts(&self) -> Vec<Act> {
        match &self.control {
            Control::None | Control::Value(_) => vec![],
            Control::Button(b) => b.able.then(|| b.act.clone()).into_iter().collect(),
            Control::Switch { able, act, .. } => able.then(|| act.clone()).into_iter().collect(),
            Control::Segments(c) => c.iter().map(|c| c.act.clone()).collect(),
            Control::Slider { able, .. } => {
                if *able {
                    vec![Act::VolumeStep(-5), Act::Volume, Act::VolumeStep(5)]
                } else {
                    vec![]
                }
            }
            Control::Radio { act, .. } | Control::Link(act) => vec![act.clone()],
        }
    }
}

struct Build {
    lang: Lang,
    out: Vec<Block>,
}

impl Build {
    fn t(&self, vi: &str, en: &str) -> String {
        if self.lang == Lang::Vi { vi } else { en }.to_string()
    }
    fn name(&self, names: [&str; 2]) -> String {
        names[usize::from(self.lang == Lang::En)].to_string()
    }
    fn heading(&mut self, vi: &str, en: &str) {
        let s = self.t(vi, en);
        self.out.push(Block::Heading(s));
    }
    fn note(&mut self, text: String) {
        self.out.push(Block::Note(text));
    }
    /// A row of the catalogue, which gives it its title.
    fn row(&mut self, key: &'static str, sub: impl Into<String>, control: Control) {
        let title = catalog::entry(key).map_or_else(String::new, |e| self.name(e.names));
        self.out.push(Block::Row(Row { key: Some(key), title, sub: sub.into(), control }));
    }
    fn button(&self, vi: &str, en: &str, act: Act, able: bool) -> Control {
        Control::Button(Button { label: self.t(vi, en), act, able })
    }
    fn switch(on: Option<bool>, act: fn(bool) -> Act) -> Control {
        // Not read yet: shown off and not clickable.
        let value = on.unwrap_or(false);
        Control::Switch { on: value, able: on.is_some(), act: act(!value) }
    }
    fn version(&self, p: &Program) -> String {
        match (&p.path, &p.version) {
            (None, _) => self.t("Chưa cài", "Not installed"),
            (Some(_), Some(v)) => format!("{} {v}", self.t("Phiên bản", "Version")),
            (Some(_), None) => self.t("Không rõ phiên bản", "Version unknown"),
        }
    }
    fn reading(&self) -> String {
        self.t("Đang đọc…", "Reading…")
    }
    fn default_state(&self, s: Option<Status>) -> String {
        match s {
            Some(Status::On) => self.t("Bật: mở bằng Tệp", "On: Files opens"),
            Some(Status::Off) => self.t("Tắt: mở như Windows đã đặt", "Off: opens the way Windows is set"),
            Some(Status::Partial) => self.t(
                "Một phần: chỉ có một số khóa trỏ tới Tệp này. Bật lại để làm cho đủ, hoặc bấm Khôi phục.",
                "Partial: only some keys point to this copy of Files. Switch on to complete it, or press Restore.",
            ),
            None => self.t("Không đọc được trạng thái", "The state cannot be read"),
        }
    }
}

/// The page as it is shown. With a query in the search field, the results take its place.
pub fn blocks(page: Page, query: &str, f: &Facts, lang: Lang, version: &str) -> Vec<Block> {
    let mut b = Build { lang, out: vec![] };
    if query.trim().is_empty() {
        match page {
            Page::Overview => overview(&mut b, f),
            Page::Taskbar => taskbar(&mut b, f),
            Page::Files => files(&mut b, f),
            Page::Look => look(&mut b, f),
            Page::Sound => sound(&mut b, f),
            Page::System => system(&mut b),
            Page::About => about(&mut b, f, version),
        }
    } else {
        results(&mut b, query);
    }
    b.out
}

fn results(b: &mut Build, query: &str) {
    let found = search::search(query);
    if found.is_empty() {
        let s = b.t("Không tìm thấy cài đặt nào.", "No setting was found.");
        b.note(s);
    }
    for f in found {
        let title = b.name(f.names);
        let sub = b.name(f.page.names());
        b.out.push(Block::Row(Row { key: None, title, sub, control: Control::Link(Act::Jump(f.key)) }));
    }
}

fn overview(b: &mut Build, f: &Facts) {
    b.heading("Máy này", "This computer");
    let wait = b.reading();
    let value = |v: Option<String>| Control::Value(v.filter(|s| !s.is_empty()).unwrap_or_else(|| "—".into()));
    let m = f.machine.as_ref();
    let decimal = if b.lang == Lang::Vi { ',' } else { '.' };
    b.row("overview.device", "", value(m.map(|m| m.name.clone()).or(Some(wait.clone()))));
    b.row("overview.windows", "", value(m.map(|m| m.windows.clone()).or(Some(wait.clone()))));
    b.row("overview.processor", "", value(m.map(|m| m.processor.clone()).or(Some(wait.clone()))));
    b.row("overview.memory", "", value(m.map(|m| if m.memory > 0 { size(m.memory, decimal) } else { String::new() }).or(Some(wait.clone()))));
    let disk = m.map(|m| if m.disk_total > 0 { free_space(m.disk_free, m.disk_total, b.lang, decimal) } else { String::new() });
    b.row("overview.disk", m.map_or(String::new(), |m| m.drive.clone()), value(disk.or(Some(wait.clone()))));

    b.heading("Các phần của Windows Shell", "The parts of Windows Shell");
    let p = f.parts.clone().unwrap_or_default();
    let known = f.parts.is_some();
    let shell = if !known {
        wait.clone()
    } else {
        let state = if p.shell_running { b.t("Đang chạy", "Running") } else { b.t("Chưa chạy", "Not running") };
        format!("{state} · {}", b.version(&p.shell))
    };
    let open = if p.shell_running || !known {
        b.button("Cài đặt Barely", "Barely settings", Act::ShellSettings, known)
    } else {
        b.button("Khởi động", "Start", Act::ShellStart, p.shell.path.is_some())
    };
    b.row("overview.shell", shell, open);
    let files = if !known {
        wait.clone()
    } else {
        let default = match p.default {
            Some(Status::On) => b.t("Đang là mặc định", "The default"),
            Some(Status::Off) => b.t("Không phải mặc định", "Not the default"),
            Some(Status::Partial) => b.t("Mặc định một phần", "Partly the default"),
            None => b.t("Không rõ", "Unknown"),
        };
        format!("{default} · {}", b.version(&p.files))
    };
    let open = b.button("Mở Tệp", "Open Files", Act::OpenFiles, p.files.path.is_some());
    b.row("overview.files", files, open);
    let tasks = if known { b.version(&p.tasks) } else { wait };
    let open = b.button("Mở Tác vụ", "Open Task Manager", Act::OpenTasks, p.tasks.path.is_some());
    b.row("overview.tasks", tasks, open);
}

fn taskbar(b: &mut Build, f: &Facts) {
    let p = f.parts.clone().unwrap_or_default();
    let known = f.parts.is_some();
    b.heading("Barely", "Barely");
    let found = p.shell.path.is_some();
    let state = if !known {
        b.reading()
    } else if !found {
        b.t("Không thấy barely.exe. Cài Windows Shell bằng setup.exe.", "barely.exe was not found. Install Windows Shell with setup.exe.")
    } else {
        let state = if p.shell_running { b.t("Đang chạy", "Running") } else { b.t("Chưa chạy", "Not running") };
        format!("{state} · {}", p.shell.path.clone().unwrap_or_default())
    };
    let button = if p.shell_running { b.button("Thoát", "Quit", Act::ShellQuit, found) } else { b.button("Khởi động", "Start", Act::ShellStart, found) };
    b.row("taskbar.running", state, button);
    let sub = if p.shell_running {
        b.t("Mở cửa sổ cài đặt riêng của Barely: thanh, đảo, phím tắt…", "Opens Barely's own window of settings: bar, islands, shortcuts…")
    } else {
        b.t("Cần khởi động Barely trước; cài đặt của nó do chính Barely hiển thị.", "Start Barely first; it shows its settings itself.")
    };
    let open = b.button("Mở", "Open", Act::ShellSettings, found && p.shell_running);
    b.row("taskbar.settings", sub, open);
    let sub = b.t("Cho riêng tài khoản này, giống công tắc trong Barely và trong Task Manager.", "For this account only, the same switch as in Barely and in Task Manager.");
    b.row("taskbar.autostart", sub, Build::switch((known && found).then_some(p.shell_autostart), Act::ShellAutostart));
    let note = b.t("Thoát Barely sẽ trả lại thanh tác vụ của Windows.", "Quitting Barely gives the Windows taskbar back.");
    b.note(note);
}

fn files(b: &mut Build, f: &Facts) {
    b.heading("Mặc định", "Default");
    let p = f.parts.clone().unwrap_or_default();
    let known = f.parts.is_some();
    for (key, state, act) in [("files.default", p.default, Act::Default as fn(bool) -> Act), ("files.win-e", p.win_e, Act::WinE)] {
        let on = state == Some(Status::On);
        // Without files.exe there is nothing to switch to; switching off always works.
        let able = known && state.is_some() && (on || p.files.path.is_some());
        let sub = if !known {
            b.reading()
        } else if p.files.path.is_none() && !on {
            b.t("Không thấy files.exe.", "files.exe was not found.")
        } else if on && key == "files.win-e" && !p.shell_running {
            b.t("Bật. Trên Windows 11 mới cần Barely đang chạy.", "On. Newer versions of Windows 11 need Barely to be running.")
        } else {
            b.default_state(state)
        };
        b.row(key, sub, Control::Switch { on, able, act: act(!on) });
    }
    let sub = b.t("Đặt lại đúng như trước khi bật. Làm được cả khi đang tắt.", "Puts back exactly what was there before. Safe to press when it is off.");
    let button = b.button("Khôi phục", "Restore", Act::Restore, true);
    b.row("files.restore", sub, button);
    left_alone(b, f);

    b.heading("Hiển thị", "View");
    let c = f.files_config;
    let segments =
        |b: &Build, pairs: [(&str, &str, Act, bool); 2]| Control::Segments(pairs.into_iter().map(|(vi, en, act, chosen)| Choice { label: b.t(vi, en), act, chosen: c.is_some() && chosen }).collect());
    let grid = c.is_some_and(|c| c.grid);
    let english = c.is_some_and(|c| c.english);
    if c.is_none() {
        let s = b.t("Không đọc được config.txt của Tệp nên không sửa gì trong đó.", "The config.txt of Files cannot be read, so nothing in it is changed.");
        b.note(s);
    }
    let view = segments(b, [("Danh sách", "List", Act::View { grid: false }, !grid), ("Lưới", "Grid", Act::View { grid: true }, grid)]);
    b.row("files.view", "", view);
    b.row("files.details", "", Build::switch(c.map(|c| c.details), Act::Details));
    b.row("files.hidden", "", Build::switch(c.map(|c| c.hidden), Act::Hidden));
    let language = segments(b, [("Tiếng Việt", "Tiếng Việt", Act::FilesEnglish(false), !english), ("English", "English", Act::FilesEnglish(true), english)]);
    b.row("files.language", "", language);
    let note = b.t("Cửa sổ Tệp đang mở giữ lựa chọn cũ; hãy đóng nó trước khi đổi.", "An open window of Files keeps its old choices; close it before changing them.");
    b.note(note);
}

fn left_alone(b: &mut Build, f: &Facts) {
    if !f.left.is_empty() {
        let s = b.t("Những khóa sau đã bị chương trình khác sửa nên giữ nguyên:", "These keys were changed by someone else and are left as they are:");
        b.note(s);
        for key in &f.left {
            b.note(format!("HKCU\\Software\\Classes\\{key}"));
        }
    }
}

fn look(b: &mut Build, f: &Facts) {
    b.heading("Màu của Windows", "Colours of Windows");
    let l = f.looks;
    let sub = b.t("Cửa sổ của các ứng dụng, kể cả cửa sổ này", "The windows of apps, this one too");
    b.row("look.apps", sub, Build::switch(l.map(|l| l.apps_dark), Act::AppsDark));
    let sub = b.t("Thanh tác vụ, menu Start và các bảng của Windows", "The taskbar, Start and the panels of Windows");
    b.row("look.system", sub, Build::switch(l.map(|l| l.system_dark), Act::SystemDark));
    let sub = b.t("Nền mờ nhìn xuyên được", "Backgrounds that shine through");
    b.row("look.transparency", sub, Build::switch(l.map(|l| l.transparency), Act::Transparency));
    let note = b.t("Đổi ngay cho tài khoản này. Một số ứng dụng chỉ đổi màu khi mở lại.", "Takes effect at once for this account. Some apps only change when opened again.");
    b.note(note);
    round_buttons(b, f);
}

fn round_buttons(b: &mut Build, f: &Facts) {
    b.heading("Cửa sổ của mọi chương trình", "The windows of every program");
    let p = f.parts.clone().unwrap_or_default();
    let found = p.buttons.path.is_some();
    let sub = if f.parts.is_none() {
        b.reading()
    } else if !found {
        b.t("Không thấy buttons.exe. Cài Windows Shell bằng setup.exe.", "buttons.exe was not found. Install Windows Shell with setup.exe.")
    } else {
        b.t("Vẽ đè lên nút gốc ở góc phải, kể cả sau khi khởi động lại máy", "Drawn over the original ones at the right, also after a restart")
    };
    b.row("look.buttons", sub, Build::switch(found.then_some(p.buttons_on), Act::Buttons));
    let sub = if p.buttons_skip.is_empty() {
        b.t("Bấm chuột phải vào nút tròn để giữ nút gốc cho một chương trình.", "Press the right mouse button on the round ones to keep the original ones of a program.")
    } else {
        p.buttons_skip.join(", ")
    };
    let button = b.button("Đặt lại", "Reset", Act::ButtonsAll, !p.buttons_skip.is_empty());
    b.row("look.skip", sub, button);
}

fn sound(b: &mut Build, f: &Facts) {
    b.heading("Đầu ra", "Output");
    let s = f.sound.clone().unwrap_or_default();
    let able = f.sound.is_some() && !s.device.is_empty();
    let sub = if f.sound.is_none() {
        b.reading()
    } else if able {
        format!("{}%", (s.volume * 100.0).round())
    } else {
        b.t("Không có thiết bị phát", "There is no output device")
    };
    b.row("sound.volume", sub, Control::Slider { value: s.volume, able });
    b.row("sound.mute", "", Build::switch(able.then_some(s.muted), Act::Mute));
    let sub = if s.devices.is_empty() { b.t("Không thấy thiết bị nào", "No device was found") } else { String::new() };
    b.row("sound.device", sub, Control::None);
    for (id, name) in s.devices {
        let chosen = id == s.device;
        b.out.push(Block::Row(Row { key: None, title: name, sub: String::new(), control: Control::Radio { chosen, act: Act::Device(id) } }));
    }
}

fn system(b: &mut Build) {
    let note = b.t("Các mục này mở đúng trang trong Cài đặt của Windows.", "These open the matching page of the Settings of Windows.");
    b.note(note);
    for (i, group) in GROUPS.iter().enumerate() {
        let heading = b.name(*group);
        b.out.push(Block::Heading(heading));
        for l in LINKS.iter().filter(|l| l.group == i) {
            let title = b.name(l.names);
            b.out.push(Block::Row(Row { key: Some(l.uri), title, sub: String::new(), control: Control::Link(Act::Link(l.uri)) }));
        }
    }
}

fn about(b: &mut Build, f: &Facts, version: &str) {
    b.heading("Windows Shell", "Windows Shell");
    let p = f.parts.clone().unwrap_or_default();
    let of = |name: &str, p: &Program| format!("{name} {}", p.version.clone().unwrap_or_else(|| "—".into()));
    let parts = if f.parts.is_some() { [of("Barely", &p.shell), of("Tệp", &p.files), of("Tác vụ", &p.tasks)].join(" · ") } else { b.reading() };
    b.row("about.version", parts, Control::Value(version.to_string()));
    b.row("about.licence", "GNU General Public License v3.0", Control::Value("GPL-3.0".into()));
    let sub = b.t("Thanh tác vụ dựa trên Smooth của fursonek và những người đóng góp.", "The taskbar is based on Smooth by fursonek and its contributors.");
    b.row("about.credit", sub, Control::None);
    b.row("about.source", "github.com/dzxje/Windows-Shell", Control::Link(Act::Source));
    b.row("about.language", "", {
        let english = b.lang == Lang::En;
        Control::Segments(vec![Choice { label: "Tiếng Việt".into(), act: Act::English(false), chosen: !english }, Choice { label: "English".into(), act: Act::English(true), chosen: english }])
    });

    b.heading("Hoàn tác", "Undo");
    let sub = b.t("Thư mục và Win+E lại mở như trước khi dùng Tệp.", "Folders and Win+E open as they did before Files.");
    let button = b.button("Khôi phục", "Restore", Act::Restore, true);
    b.row("about.restore", sub, button);
    left_alone(b, f);
    let sub = if p.setup.is_some() {
        b.t("Chạy trình cài đặt; nó sẽ hỏi lại trước khi gỡ.", "Runs the installer, which asks before it removes anything.")
    } else {
        b.t("Chưa cài bằng setup.exe nên không có gì để gỡ.", "Not installed with setup.exe, so there is nothing to remove.")
    };
    let button = b.button("Gỡ cài đặt", "Uninstall", Act::Uninstall, p.setup.is_some());
    b.row("about.uninstall", sub, button);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::ENTRIES;
    use crate::demo;

    fn keys(page: Page, f: &Facts) -> Vec<&'static str> {
        blocks(page, "", f, Lang::Vi, "1").iter().filter_map(|b| if let Block::Row(r) = b { r.key } else { None }).collect()
    }
    #[test]
    fn everything_the_search_finds_is_on_its_page_read_or_not() {
        for f in [Facts::default(), demo::facts()] {
            for e in ENTRIES {
                assert!(keys(e.page, &f).contains(&e.key), "{}", e.key);
            }
            for l in LINKS {
                assert!(keys(Page::System, &f).contains(&l.uri), "{}", l.uri);
            }
        }
    }
    #[test]
    fn nothing_can_be_switched_before_it_was_read() {
        for page in [Page::Taskbar, Page::Look, Page::Sound] {
            for block in blocks(page, "", &Facts::default(), Lang::En, "1") {
                if let Block::Row(r) = block {
                    assert_eq!(r.acts(), vec![], "{}", r.title);
                }
            }
        }
    }
    fn switch(f: &Facts) -> Option<(bool, bool)> {
        blocks(Page::Files, "", f, Lang::En, "1").into_iter().find_map(|b| match b {
            Block::Row(Row { key: Some("files.default"), control: Control::Switch { on, able, .. }, .. }) => Some((on, able)),
            _ => None,
        })
    }
    #[test]
    fn the_default_switch_says_what_is_so() {
        let mut f = demo::facts();
        for (status, on) in [(Status::On, true), (Status::Off, false), (Status::Partial, false)] {
            f.parts.as_mut().unwrap().default = Some(status);
            assert_eq!(switch(&f), Some((on, true)));
        }
        f.parts.as_mut().unwrap().files.path = None;
        assert_eq!(switch(&f), Some((false, false)));
        f.parts.as_mut().unwrap().default = Some(Status::On);
        assert_eq!(switch(&f), Some((true, true)));
    }
    #[test]
    fn a_switch_that_moved_is_still_the_same_control() {
        let mut f = demo::facts();
        let acts = |f: &Facts| blocks(Page::Look, "", f, Lang::En, "1").into_iter().filter_map(|b| if let Block::Row(r) = b { Some(r.acts()) } else { None }).flatten().collect::<Vec<_>>();
        let before = acts(&f);
        f.looks.as_mut().unwrap().apps_dark ^= true;
        assert_eq!(before[0].flipped().as_ref(), acts(&f).first());
    }
    #[test]
    fn a_query_takes_the_place_of_the_page() {
        let found = blocks(Page::Look, "am luong", &demo::facts(), Lang::Vi, "1");
        assert!(matches!(&found[0], Block::Row(r) if r.control == Control::Link(Act::Jump("sound.volume"))));
        assert!(matches!(blocks(Page::Look, "qqqq", &Facts::default(), Lang::Vi, "1").as_slice(), [Block::Note(_)]));
    }

    #[test]
    fn rows_of_a_section_share_a_box() {
        let row = || Block::Row(Row { key: None, title: "a".into(), sub: String::new(), control: Control::None });
        let head = || Block::Heading("h".into());
        let note = || Block::Note("n".into());
        let page = [head(), row(), row(), note(), head(), row()];
        assert_eq!(boxes(&page), [1..3, 5..6]);
        let gaps: Vec<f32> = (0..page.len()).map(|i| gap(i.checked_sub(1).map(|i| &page[i]), &page[i])).collect();
        assert_eq!(gaps, [0.0, 0.0, 0.0, 8.0, 24.0, 0.0]);
        assert_eq!(boxes(&[note()]), []);
    }
}
