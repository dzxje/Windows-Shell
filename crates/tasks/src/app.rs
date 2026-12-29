//! The program: what happened goes in, the state changes, and the window is painted again if it has to be.
use crate::state::*;
use crate::sys;
use crate::ui::{Spot, Ui};
use crate::views::{frame, processes, table};
use crate::worker::{self, News, Order, Want};
use smooth_compose::Bitmap;
use smooth_shapes::Rect;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use tasks_core::list::{self, Role};
use tasks_core::model::{Fail, Kind, Priority, Verb};
use tasks_core::text::Lang;
use window::canvas::{self, Canvas, Typed};
use window::look::Look;
use window::win::{self, Ev, Program};
use windows::core::{h, w, Result, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: win::Class = win::Class { name: w!("WindowsShellTasks"), least: (720.0, 460.0), first: (980.0, 680.0) };
const LANGUAGE: &str = "tasks-language.txt";

struct App {
    h: HWND,
    canvas: Canvas,
    orders: Sender<Order>,
    news: Receiver<News>,
    st: State,
    spots: Vec<Spot>,
    port: Rect,
    tall: f32,
    dirty: bool,
    /// Numbers were asked for and have not come yet.
    waiting: bool,
    typed: Typed,
    note_until: Option<Instant>,
}

pub fn run(page: Page, lang: Option<Lang>) -> Result<()> {
    // Has to live as long as the thread.
    let _queue = canvas::start_thread()?;
    let kept = if canvas::kept_english(LANGUAGE) { Lang::En } else { Lang::Vi };
    let look = Look::of_windows();
    let st = State { page, lang: lang.unwrap_or(kept), look, elevated: sys::act::elevated(), ..Default::default() };
    let h = win::create(&CLASS, st.t("Tác vụ", "Tasks"))?;
    win::dress(h, look.pal.dark, look.clear);
    let canvas = Canvas::new(h)?;
    let (orders, news) = worker::start(h);
    let mut app = App { h, canvas, orders, news, st, spots: vec![], port: Rect::default(), tall: 0.0, dirty: true, waiting: false, typed: Typed::default(), note_until: None };
    app.ask();
    if page == Page::Startup {
        app.order(Order::Startup);
    }
    app.paint();
    // The program goes before the thread's queue does.
    win::run(h, Box::new(app));
    Ok(())
}

impl App {
    fn order(&self, o: Order) {
        let _ = self.orders.send(o);
    }
    fn ask(&mut self) {
        if !self.waiting {
            self.waiting = true;
            let p = self.st.page;
            self.order(Order::Sample(Want {
                procs: matches!(p, Page::Processes | Page::Past | Page::Users | Page::Details),
                details: p == Page::Details,
                gpu: matches!(p, Page::Processes | Page::Performance | Page::Details),
                sessions: p == Page::Users,
                services: p == Page::Services,
            }));
        }
    }
    fn at(&self, x: f32, y: f32) -> Option<&Spot> {
        self.spots.iter().rev().find(|s| s.r.contains(x, y))
    }
    fn note(&mut self, s: &str) {
        self.st.note = Some(s.into());
        self.note_until = Some(Instant::now() + Duration::from_secs(4));
        self.dirty = true;
    }

    fn read_news(&mut self) {
        while let Ok(n) = self.news.try_recv() {
            match n {
                News::Sample(procs, reading, sessions) => {
                    self.waiting = false;
                    self.st.charts.take(&reading);
                    self.st.reading = *reading;
                    if let Some(s) = sessions {
                        self.st.sessions = s;
                    }
                    if let Some(p) = procs {
                        self.st.past.take(&p);
                        self.st.procs = p;
                        self.sort();
                    }
                    self.dirty |= self.st.page != Page::Startup;
                }
                News::Icon(path, p) => {
                    self.st.icons.insert(path, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                    self.dirty = true;
                }
                News::Startup(list) => {
                    self.st.startup = Some(list);
                    self.dirty = true;
                }
                News::Services(list) => {
                    self.st.services = Some(list);
                    self.sort();
                    self.dirty = true;
                }
                News::About(name, text) => {
                    self.st.about.insert(name, text);
                    self.dirty = true;
                }
                News::Changed => self.ask(),
                News::Failed(f) => {
                    let s = match f {
                        Fail::Denied => self.st.t("Windows không cho phép. Cần quyền quản trị.", "Windows does not allow it. Administrator rights are needed.").to_string(),
                        Fail::Gone if self.st.page == Page::Services => self.st.t("Dịch vụ vừa đổi trạng thái. Hãy xem lại.", "The service has changed meanwhile. Please look again.").to_string(),
                        Fail::Gone => self.st.t("Tiến trình đã kết thúc rồi.", "The process has already ended.").to_string(),
                        Fail::Needed => self.st.t("Dịch vụ khác đang cần dịch vụ này. Hãy dừng chúng trước.", "Other services need this one. Stop them first.").to_string(),
                        Fail::Missing => self.st.t("Không tìm thấy. Kiểm tra lại tên đã gõ.", "Not found. Check what was typed.").to_string(),
                        Fail::Other(c) => format!("{} ({c:#x})", self.st.t("Không làm được", "That did not work")),
                    };
                    self.note(&s);
                    self.ask();
                }
            }
        }
    }

    fn sort(&mut self) {
        self.st.sort_rows();
        if self.st.chosen.is_some() && self.st.row().is_none() {
            // A closed group or the search may hide it; it is only forgotten when it has ended.
            let gone = match &self.st.chosen {
                Some(RowKey::Process(id)) => !self.st.procs.iter().any(|p| p.id == *id),
                Some(RowKey::Group(_)) | None => true,
                Some(RowKey::Service(n)) => !self.st.services.iter().flatten().any(|s| s.name == *n),
                Some(RowKey::Session(id)) => !self.st.sessions.iter().any(|s| s.id == *id),
                Some(RowKey::App(_)) => false,
            };
            if gone {
                self.st.chosen = None;
            }
        }
    }

    fn scroll_to(&mut self, y: f32) {
        let y = y.min(self.tall - self.port.h).max(0.0);
        if y != self.st.scroll {
            self.st.scroll = y;
            self.dirty = true;
        }
    }

    /// Opens a page. The chosen process stays chosen where processes are shown.
    fn open(&mut self, p: Page) {
        if p != self.st.page {
            self.st.page = p;
            self.st.view.query.clear();
            let process = matches!(self.st.chosen, Some(RowKey::Process(_)));
            if !(process && matches!(p, Page::Processes | Page::Details)) {
                self.st.chosen = None;
            }
            self.sort();
        }
        self.st.scroll = 0.0;
        self.st.typing = false;
        match p {
            Page::Startup => self.order(Order::Startup),
            // What the last page asked for is not what this one needs.
            _ => {
                self.waiting = false;
                self.ask();
            }
        }
    }

    fn choose(&mut self, k: RowKey) {
        if let RowKey::Service(name) = &k {
            if !self.st.about.contains_key(name) {
                self.order(Order::About(name.clone()));
            }
        }
        self.st.chosen = Some(k);
    }

    /// Asks first, or does it at once.
    fn put(&mut self, ask: Ask, first: bool) {
        if first {
            self.st.focus = Some(Act::Cancel);
            self.st.ask = Some(ask);
        } else {
            self.carry_out(ask);
        }
    }
    fn carry_out(&mut self, q: Ask) {
        match q.todo {
            Todo::End | Todo::Tree => self.order(Order::End(q.ids)),
            Todo::Priority(p) => {
                if let Some(id) = q.ids.first() {
                    self.order(Order::Priority(*id, p));
                }
            }
            Todo::Service(verb, name, pid) => {
                self.order(Order::Control(name, pid, verb));
                let s = self.st.t("Đã gửi yêu cầu tới dịch vụ.", "The service was asked.").to_string();
                self.note(&s);
            }
        }
    }
    /// Whether one of them belongs to Windows, and whether Windows stops without one.
    fn weight(&self, ids: &[tasks_core::model::Id]) -> (bool, bool) {
        let mut all = self.st.procs.iter().filter(|p| ids.contains(&p.id)).peekable();
        let (mut system, mut critical) = (false, false);
        for p in all.by_ref() {
            system |= p.kind == Kind::Windows;
            critical |= p.critical;
        }
        (system, critical)
    }

    /// The menu of the chosen row, at a place in the window.
    fn menu(&mut self, at: (f32, f32)) {
        if let Some(t) = self.st.target() {
            self.st.menu = Some(Menu { at, items: table::menu_of(&self.st, &t) });
        } else if let Some(s) = self.st.service() {
            let stop = s.can_stop && s.state != tasks_core::model::Run::Stopping;
            let items = vec![
                Item::new(self.st.t("Chạy", "Start"), Act::Service(Verb::Start), s.state == tasks_core::model::Run::Stopped),
                Item::new(self.st.t("Dừng", "Stop"), Act::Service(Verb::Stop), stop),
                Item::new(self.st.t("Chạy lại", "Restart"), Act::Service(Verb::Restart), stop),
            ];
            self.st.menu = Some(Menu { at, items });
        }
        self.dirty = true;
    }

    fn act(&mut self, a: Act) {
        self.dirty = true;
        let menu = self.st.menu.take();
        if menu.is_some() {
            self.st.focus = None;
        }
        match a {
            Act::Page(p) => self.open(p),
            Act::CloseMenu => {}
            Act::Order(i) => {
                let (by, up) = self.st.sorted(self.st.page);
                self.st.orders.insert(self.st.page, (i, by == i && !up));
                self.sort();
            }
            Act::ToDetails => {
                self.open(Page::Details);
                self.show_chosen();
            }
            Act::EndTree => {
                let Some(t) = self.st.target() else { return };
                let Some(id) = t.ids.first() else { return };
                let ids = list::below(&self.st.procs, *id);
                let (system, critical) = self.weight(&ids);
                self.put(Ask { todo: Todo::Tree, title: t.title, ids, critical, system }, true);
            }
            Act::PriorityMenu => {
                let Some(id) = self.st.target().and_then(|t| t.ids.first().copied()) else { return };
                let now = self.st.procs.iter().find(|p| p.id == id).map(|p| p.priority);
                let items = Priority::ALL.map(|p| Item { ticked: now == Some(p), ..Item::new(crate::lines::priority(&self.st, p), Act::Priority(p), true) }).into();
                // Where the menu before it was, or under its button.
                let button = self.spots.iter().find(|s| s.act == Act::PriorityMenu).map(|s| (s.r.x, s.r.bottom() + 4.0));
                let at = menu.map(|m| m.at).or(button).unwrap_or((self.port.x + 40.0, self.port.y));
                self.st.menu = Some(Menu { at, items });
            }
            Act::Priority(p) => {
                let Some(t) = self.st.target().filter(|t| t.single) else { return };
                let (system, critical) = self.weight(&t.ids);
                self.put(Ask { todo: Todo::Priority(p), title: t.title, ids: t.ids, critical, system }, system || p == Priority::Realtime);
            }
            Act::Service(verb) => {
                let Some(s) = self.st.service() else { return };
                let ask = Ask { todo: Todo::Service(verb, s.name.clone(), s.pid), title: s.title.clone(), ids: vec![], critical: false, system: false };
                self.put(ask, verb != Verb::Start);
            }
            Act::RunOpen => {
                self.st.run = Some(RunBox::default());
                self.st.typing = false;
                self.st.focus = None;
            }
            Act::RunField => {}
            Act::RunAdmin => {
                if let Some(b) = &mut self.st.run {
                    b.admin = !b.admin;
                }
            }
            Act::RunGo => {
                if self.st.run.as_ref().is_some_and(|b| !b.text.trim().is_empty()) {
                    if let Some(b) = self.st.run.take() {
                        self.order(Order::Run(b.text, b.admin && !self.st.elevated));
                    }
                    self.st.focus = None;
                }
            }
            Act::Sort(s) => {
                self.st.view.ascending = self.st.view.sort == s && !self.st.view.ascending;
                self.st.view.sort = s;
                self.sort();
            }
            Act::Row(k) => self.choose(k),
            Act::Toggle(k) => {
                if !self.st.view.open.remove(&k) {
                    self.st.view.open.insert(k);
                }
                self.sort();
            }
            Act::Flat => {
                self.st.view.flat = !self.st.view.flat;
                self.st.scroll = 0.0;
                self.sort();
            }
            Act::Search => self.st.typing = true,
            Act::ClearSearch => {
                self.st.view.query.clear();
                self.st.scroll = 0.0;
                self.sort();
            }
            Act::End => {
                let Some(t) = self.st.target() else { return };
                let (system, critical) = self.weight(&t.ids);
                let first = critical || system || t.ids.len() > 1;
                self.put(Ask { todo: Todo::End, title: t.title, ids: t.ids, critical, system }, first);
            }
            Act::Stay => {}
            Act::Confirm => {
                if let Some(q) = self.st.ask.take() {
                    self.carry_out(q);
                }
                self.st.focus = None;
            }
            Act::Cancel => {
                self.st.ask = None;
                self.st.run = None;
                self.st.focus = None;
            }
            Act::Efficiency => {
                if let Some((id, on)) = self.st.target().filter(|t| t.single).and_then(|t| Some((*t.ids.first()?, !t.efficient))) {
                    self.order(Order::Efficiency(id, on));
                }
            }
            Act::Reveal => {
                if let Some(p) = self.st.target().map(|t| t.path).filter(|p| !p.is_empty()) {
                    self.order(Order::Reveal(p));
                }
            }
            Act::Metric(m) => self.st.metric = m,
            Act::Startup(i) => {
                let Some(s) = self.st.startup.as_mut().and_then(|l| l.get_mut(i)) else { return };
                let item = s.clone();
                // Shown at once; the list that comes back says what really happened.
                s.enabled = !s.enabled;
                self.order(Order::Switch(item.clone(), !item.enabled));
            }
            Act::Language => {
                self.st.lang = if self.st.lang == Lang::Vi { Lang::En } else { Lang::Vi };
                let _ = unsafe { SetWindowTextW(self.h, &HSTRING::from(self.st.t("Tác vụ", "Tasks"))) };
                canvas::keep_language(LANGUAGE, self.st.lang == Lang::En);
                self.sort();
            }
            Act::Elevate => {
                let Ok(me) = std::env::current_exe() else { return };
                // Above 32 means it started; otherwise the question of Windows was answered with no.
                let r = unsafe { ShellExecuteW(None, h!("runas"), &HSTRING::from(me.as_os_str()), None, None, SW_SHOWNORMAL) };
                if r.0 as usize > 32 {
                    self.post(WM_CLOSE);
                }
            }
            Act::Minimize => {
                let _ = unsafe { ShowWindow(self.h, SW_MINIMIZE) };
            }
            Act::Maximize => {
                let _ = unsafe { ShowWindow(self.h, if self.st.maximized { SW_RESTORE } else { SW_MAXIMIZE }) };
            }
            Act::Close => self.post(WM_CLOSE),
        }
    }
    fn post(&self, msg: u32) {
        let _ = unsafe { PostMessageW(Some(self.h), msg, WPARAM(0), LPARAM(0)) };
    }

    fn key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) {
        let over = self.st.ask.is_some() || self.st.menu.is_some() || self.st.run.is_some();
        let list = !matches!(self.st.page, Page::Performance | Page::Startup) && !over;
        let ends = matches!(self.st.page, Page::Processes | Page::Details);
        match k {
            VK_ESCAPE => {
                if self.st.menu.is_some() {
                    self.act(Act::CloseMenu);
                } else if self.st.ask.is_some() || self.st.run.is_some() {
                    self.act(Act::Cancel);
                } else if !self.st.view.query.is_empty() {
                    self.act(Act::ClearSearch);
                }
                self.st.typing = false;
                self.st.focus = None;
                self.dirty = true;
            }
            VK_TAB if !ctrl => {
                // Rows have the arrow keys.
                let mut all: Vec<Act> = vec![];
                for s in &self.spots {
                    if !matches!(s.act, Act::Row(_) | Act::Toggle(_) | Act::Stay | Act::CloseMenu) && !all.contains(&s.act) {
                        all.push(s.act.clone());
                    }
                }
                if all.is_empty() {
                    return;
                }
                let n = all.len();
                let now = self.st.focus.as_ref().and_then(|f| all.iter().position(|a| a == f));
                let next = match (now, shift) {
                    (Some(i), false) => (i + 1) % n,
                    (Some(i), true) => (i + n - 1) % n,
                    (None, false) => 0,
                    (None, true) => n - 1,
                };
                self.st.typing = all[next] == Act::Search;
                self.st.focus = Some(all[next].clone());
                self.dirty = true;
            }
            VK_RETURN if self.st.run.is_some() && matches!(self.st.focus, None | Some(Act::RunField)) => self.act(Act::RunGo),
            // A blank is typed there and no button is pressed by it.
            VK_SPACE if self.st.run.is_some() && matches!(self.st.focus, None | Some(Act::RunField)) => {}
            VK_V if ctrl && (self.st.run.is_some() || (list && self.st.page.searches())) => {
                let text: String = canvas::pasted().unwrap_or_default().chars().filter(|c| !c.is_control()).take(2000).collect();
                self.write(|t| t.push_str(&text));
            }
            // Up and down go through a menu as Tab does.
            VK_UP | VK_DOWN if self.st.menu.is_some() => self.key(VK_TAB, false, k == VK_UP),
            VK_RETURN | VK_SPACE if !self.st.typing => {
                if let Some(a) = self.st.focus.clone().filter(|f| self.spots.iter().any(|s| s.act == *f)) {
                    self.act(a);
                }
            }
            _ if over => {}
            VK_1 | VK_2 | VK_3 | VK_4 | VK_5 | VK_6 | VK_7 if ctrl => self.act(Act::Page(Page::ALL[(k.0 - VK_1.0) as usize])),
            VK_N if ctrl => self.act(Act::RunOpen),
            VK_APPS | VK_F10 if list && (k == VK_APPS || shift) => {
                if let Some((y, h)) = self.place_of_chosen() {
                    self.menu((self.port.x + 40.0, self.port.y + y + h - self.st.scroll));
                }
            }
            VK_F if ctrl && list && self.st.page.searches() => self.act(Act::Search),
            VK_F5 => {
                self.ask();
                if self.st.page == Page::Startup {
                    self.order(Order::Startup);
                }
            }
            VK_DELETE if list && ends && !self.st.typing => self.act(Act::End),
            VK_UP if list => self.step(-1),
            VK_DOWN if list => self.step(1),
            VK_HOME if list && !self.st.typing => self.step(isize::MIN / 2),
            VK_END if list && !self.st.typing => self.step(isize::MAX / 2),
            VK_LEFT | VK_RIGHT if list && !self.st.typing => {
                if let Some(Role::Group { key, open }) = self.st.row().map(|r| r.role.clone()) {
                    if open != (k == VK_RIGHT) {
                        self.act(Act::Toggle(key));
                    }
                }
            }
            VK_PRIOR => self.scroll_to(self.st.scroll - self.port.h),
            VK_NEXT => self.scroll_to(self.st.scroll + self.port.h),
            _ => {}
        }
    }

    /// Choose the row that many places further on, and bring it into view.
    fn step(&mut self, by: isize) {
        let all = self.places();
        if all.is_empty() {
            return;
        }
        let now = self.st.chosen.as_ref().and_then(|c| all.iter().position(|p| p.2 == *c));
        let to = now.map_or(if by < 0 { all.len() as isize - 1 } else { 0 }, |i| (i as isize).saturating_add(by).clamp(0, all.len() as isize - 1));
        let to = if now.is_none() && by.unsigned_abs() > 1 {
            if by < 0 {
                0
            } else {
                all.len() as isize - 1
            }
        } else {
            to
        };
        let k = all[to as usize].2.clone();
        self.choose(k);
        self.st.typing = false;
        self.show_chosen();
        self.dirty = true;
    }

    /// Every row that can be chosen, with its top and height in the scrolled list.
    fn places(&self) -> Vec<(f32, f32, RowKey)> {
        if self.st.page == Page::Processes {
            let rows = &self.st.rows;
            return rows.iter().enumerate().filter_map(|(i, r)| key(r).map(|k| (processes::place(rows, i), k))).map(|((y, h), k)| (y, h, k)).collect();
        }
        self.st.lines.iter().enumerate().map(|(i, l)| (i as f32 * table::ROW, table::ROW, l.key.clone())).collect()
    }
    fn place_of_chosen(&self) -> Option<(f32, f32)> {
        let c = self.st.chosen.as_ref()?;
        self.places().into_iter().find(|p| p.2 == *c).map(|p| (p.0, p.1))
    }
    fn show_chosen(&mut self) {
        let Some((y, h)) = self.place_of_chosen() else { return };
        if self.st.page != Page::Processes {
            self.tall = self.st.lines.len() as f32 * table::ROW;
        }
        if y < self.st.scroll {
            self.scroll_to(y);
        } else if y + h > self.st.scroll + self.port.h {
            self.scroll_to(y + h - self.port.h);
        }
    }

    /// Changes what is typed: what is to be started, or else what is searched for.
    fn write(&mut self, change: impl FnOnce(&mut String)) {
        self.dirty = true;
        if let Some(b) = &mut self.st.run {
            change(&mut b.text);
            self.st.focus = None;
            return;
        }
        self.st.typing = true;
        self.st.focus = None;
        change(&mut self.st.view.query);
        self.st.scroll = 0.0;
        self.sort();
    }

    fn char(&mut self, c: u16) {
        let Some(ch) = self.typed.take(c) else { return };
        let running = self.st.run.is_some();
        if self.st.ask.is_some() || self.st.menu.is_some() || !(running || self.st.page.searches()) {
            return;
        }
        // On a button of the box a blank presses it.
        if running && !matches!(self.st.focus, None | Some(Act::RunField)) {
            return;
        }
        match ch {
            '\u{8}' => {
                if running || !self.st.view.query.is_empty() {
                    self.write(|t| {
                        t.pop();
                    });
                }
            }
            // Ctrl+Backspace.
            '\u{7f}' => self.write(String::clear),
            ' ' if !running && !self.st.typing => {}
            ch if ch.is_control() => {}
            // Typing anywhere on the page searches.
            ch => self.write(|t| t.push(ch)),
        }
    }
}

impl Program for App {
    fn covers(&self, x: f32, y: f32) -> bool {
        self.at(x, y).is_some()
    }

    fn on(&mut self, ev: Ev) {
        match ev {
            Ev::Move(x, y) => {
                let over = self.at(x, y).map(|s| s.act.clone());
                if over != self.st.hover {
                    self.st.hover = over;
                    self.dirty = true;
                }
            }
            Ev::Leave => {
                self.dirty |= self.st.hover.take().is_some();
            }
            Ev::Press(x, y, twice) => {
                let on = self.at(x, y).map(|s| s.act.clone());
                self.dirty = true;
                self.st.focus = None;
                // A press beside the menu only closes it.
                if on == Some(Act::CloseMenu) {
                    self.act(Act::CloseMenu);
                    self.st.down = None;
                    return;
                }
                if on != Some(Act::Search) {
                    self.st.typing = false;
                }
                if let (true, Some(Act::Row(RowKey::Group(k)))) = (twice, &on) {
                    let k = k.clone();
                    self.act(Act::Toggle(k));
                } else if let (true, Some(Act::Row(RowKey::Process(_))), Page::Processes) = (twice, &on, self.st.page) {
                    self.act(Act::ToDetails);
                } else if let Some(Act::Row(_)) = on {
                    self.act(on.clone().unwrap_or(Act::Cancel));
                }
                self.st.down = on;
            }
            Ev::Release(x, y) => {
                let on = self.at(x, y).map(|s| s.act.clone());
                let down = self.st.down.take();
                self.dirty = true;
                if let Some(a) = down.filter(|d| Some(d) == on.as_ref() && !matches!(d, Act::Row(_))) {
                    self.act(a);
                }
            }
            Ev::Right(x, y) => {
                if self.st.menu.is_some() {
                    self.act(Act::CloseMenu);
                } else if let Some(Act::Row(k)) = self.at(x, y).map(|s| s.act.clone()) {
                    self.choose(k);
                    self.menu((x, y));
                }
            }
            Ev::Wheel(n) if self.st.ask.is_none() && self.st.menu.is_none() && self.st.run.is_none() => self.scroll_to(self.st.scroll - n * 3.0 * processes::ROW),
            Ev::Wheel(_) => {}
            Ev::Key(k, ctrl, shift) => self.key(k, ctrl, shift),
            Ev::Char(c) => self.char(c),
            Ev::Tick => {
                if self.note_until.is_some_and(|t| t <= Instant::now()) {
                    self.note_until = None;
                    self.st.note = None;
                    self.dirty = true;
                }
                if win::seen(self.h) {
                    self.ask();
                }
            }
            Ev::News => self.read_news(),
            Ev::Size => {
                let seen = win::seen(self.h);
                win::tick(self.h, seen);
                if seen {
                    self.ask();
                }
                self.st.maximized = unsafe { IsZoomed(self.h) }.as_bool();
                self.dirty = true;
            }
            Ev::Look => {
                let l = Look::of_windows();
                if l != self.st.look {
                    self.st.look = l;
                    win::dress(self.h, l.pal.dark, l.clear);
                    self.dirty = true;
                }
            }
            Ev::Display => self.dirty = true,
            Ev::Invoke(a) => {
                // Only what is on the screen now.
                if let Some(a) = a.downcast_ref::<Act>().filter(|a| self.spots.iter().any(|s| s.act == **a)).cloned() {
                    self.st.typing = a == Act::Search;
                    self.dirty = true;
                    self.act(a);
                }
            }
            Ev::Focus(a) => {
                if let Some(a) = a.downcast_ref::<Act>() {
                    self.st.typing = *a == Act::Search;
                    self.st.focus = Some(a.clone());
                    if matches!(a, Act::Row(_)) {
                        self.act(a.clone());
                    }
                    self.dirty = true;
                }
            }
            Ev::Active(on) => {
                self.st.inactive = !on;
                self.dirty = true;
            }
            Ev::Lost | Ev::Once => {}
        }
    }

    fn paint(&mut self) {
        if self.canvas.gfx.recover() {
            self.dirty = true;
        }
        // At most twice: a list that got shorter may leave us scrolled too far.
        for _ in 0..2 {
            if !std::mem::take(&mut self.dirty) || unsafe { IsIconic(self.h) }.as_bool() {
                return;
            }
            let mut out = (vec![], Rect::default(), 0.0, vec![]);
            let done = self.canvas.paint(self.h, |p| {
                let mut ui = Ui::new(p, &self.st);
                frame::draw(&mut ui);
                out = (std::mem::take(&mut ui.spots), ui.port, ui.tall, std::mem::take(&mut ui.wanted));
            });
            if done.is_err() {
                return;
            }
            (self.spots, self.port, self.tall) = (out.0, out.1, out.2);
            for path in out.3 {
                // Known from now on, so it is asked for once.
                self.st.icons.insert(path.clone(), None);
                self.order(Order::Icon(path));
            }
            self.scroll_to(self.st.scroll);
            window::uia::publish(self.h, self.st.t("Tác vụ", "Tasks"), win::scale(self.h), &self.spots, self.st.focus.as_ref());
        }
    }
}

pub fn failed(e: &windows::core::Error) {
    unsafe { MessageBoxW(None, &HSTRING::from(e.to_string()), w!("Tác vụ"), MB_ICONERROR) };
}
