//! The program: what happened goes in, the state changes, and the window is painted again if it has to be.
use crate::look::Look;
use crate::state::*;
use crate::ui::{Spot, Ui};
use crate::views::{frame, processes};
use crate::worker::{self, News, Order};
use crate::{sys, win};
use smooth_compose::{Bitmap, Gfx, Layer};
use smooth_shapes::Rect;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use tasks_core::list::Role;
use tasks_core::model::{Fail, Kind};
use tasks_core::text::Lang;
use windows::core::{h, w, Interface, Result, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

pub enum Ev {
    Move(f32, f32),
    Leave,
    /// With `true` it is the second click of two.
    Press(f32, f32, bool),
    Release(f32, f32),
    /// Notches, away from the user is positive.
    Wheel(f32),
    /// With Ctrl, with Shift.
    Key(VIRTUAL_KEY, bool, bool),
    Char(u16),
    Tick,
    News,
    Size,
    Look,
    Display,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
}

/// Windows calls back in the middle of things. What comes then waits until the current thing is done.
pub fn send(ev: Ev) {
    QUEUE.with(|q| q.borrow_mut().push_back(ev));
    APP.with(|a| {
        let Ok(mut a) = a.try_borrow_mut() else { return };
        let Some(app) = a.as_mut() else { return };
        while let Some(e) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
            app.on(e);
        }
        app.paint();
    });
}

/// Something to click is there, so the window is not moved by it.
pub fn covers(x: f32, y: f32) -> bool {
    APP.with(|a| a.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.at(x, y).is_some())))
}

struct App {
    h: HWND,
    gfx: Rc<Gfx>,
    layer: Layer,
    _target: DesktopWindowTarget,
    orders: Sender<Order>,
    news: Receiver<News>,
    st: State,
    spots: Vec<Spot>,
    port: Rect,
    tall: f32,
    dirty: bool,
    /// Numbers were asked for and have not come yet.
    waiting: bool,
    /// Half of a character that comes in two.
    half: Option<u16>,
    note_until: Option<Instant>,
}

fn language_file() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("WindowsShell").join("tasks-language.txt"))
}

pub fn run(page: Page, lang: Option<Lang>) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        // Has to live as long as the thread.
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let kept = language_file().and_then(|f| std::fs::read_to_string(f).ok()).map_or(Lang::Vi, |s| if s.trim() == "en" { Lang::En } else { Lang::Vi });
        let look = Look::of_windows();
        let st = State { page, lang: lang.unwrap_or(kept), look, elevated: sys::act::elevated(), ..Default::default() };
        let h = win::create(st.t("Tác vụ", "Tasks"))?;
        win::dress(h, look.pal.dark, look.clear);
        let gfx = Gfx::new()?;
        let target = gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, false)?;
        let layer = gfx.layer()?;
        target.SetRoot(&layer.visual)?;
        let (orders, news) = worker::start(h);
        let mut app = App { h, gfx, layer, _target: target, orders, news, st, spots: vec![], port: Rect::default(), tall: 0.0, dirty: true, waiting: false, half: None, note_until: None };
        app.ask();
        if page == Page::Startup {
            app.order(Order::Startup);
        }
        app.paint();
        APP.with(|a| *a.borrow_mut() = Some(app));
        let _ = ShowWindow(h, SW_SHOWNORMAL);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // Surfaces go before the thread's queue does.
        drop(APP.with(|a| a.borrow_mut().take()));
        Ok(())
    }
}

impl App {
    fn order(&self, o: Order) {
        let _ = self.orders.send(o);
    }
    fn ask(&mut self) {
        if !self.waiting {
            self.waiting = true;
            self.order(Order::Sample);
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
                if on != Some(Act::Search) {
                    self.st.typing = false;
                }
                if let (true, Some(Act::Row(RowKey::Group(k)))) = (twice, &on) {
                    let k = k.clone();
                    self.act(Act::Toggle(k));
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
            Ev::Wheel(n) if self.st.ask.is_none() => self.scroll_to(self.st.scroll - n * 3.0 * processes::ROW),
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
        }
    }

    fn read_news(&mut self) {
        while let Ok(n) = self.news.try_recv() {
            match n {
                News::Sample(procs, reading) => {
                    self.waiting = false;
                    self.st.charts.take(&reading);
                    self.st.reading = *reading;
                    self.st.procs = procs;
                    self.sort();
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
                News::Changed => self.ask(),
                News::Failed(f) => {
                    let s = match f {
                        Fail::Denied => self.st.t("Windows không cho phép. Cần quyền quản trị.", "Windows does not allow it. Administrator rights are needed.").to_string(),
                        Fail::Gone => self.st.t("Tiến trình đã kết thúc rồi.", "The process has already ended.").to_string(),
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
                _ => true,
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

    fn act(&mut self, a: Act) {
        self.dirty = true;
        match a {
            Act::Page(p) => {
                self.st.page = p;
                self.st.scroll = 0.0;
                self.st.typing = false;
                if p == Page::Startup {
                    self.order(Order::Startup);
                }
            }
            Act::Sort(s) => {
                self.st.view.ascending = self.st.view.sort == s && !self.st.view.ascending;
                self.st.view.sort = s;
                self.sort();
            }
            Act::Row(k) => self.st.chosen = Some(k),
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
                let Some(r) = self.st.row() else { return };
                let (ids, title, critical) = (r.ids.clone(), r.title.clone(), r.critical);
                let system = self.st.procs.iter().any(|p| p.kind == Kind::Windows && ids.contains(&p.id));
                if critical || system || ids.len() > 1 {
                    self.st.focus = Some(Act::Cancel);
                    self.st.ask = Some(Ask { title, ids, critical, system });
                } else {
                    self.order(Order::End(ids));
                }
            }
            Act::Stay => {}
            Act::Confirm => {
                if let Some(q) = self.st.ask.take() {
                    self.order(Order::End(q.ids));
                }
                self.st.focus = None;
            }
            Act::Cancel => {
                self.st.ask = None;
                self.st.focus = None;
            }
            Act::Efficiency => {
                if let Some((id, on)) = self.st.row().filter(|r| r.role == Role::Process).and_then(|r| Some((*r.ids.first()?, !r.efficient))) {
                    self.order(Order::Efficiency(id, on));
                }
            }
            Act::Reveal => {
                if let Some(p) = self.st.row().map(|r| r.path.clone()).filter(|p| !p.is_empty()) {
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
                if let Some(f) = language_file() {
                    let _ = f.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::write(f, if self.st.lang == Lang::En { "en" } else { "vi" });
                }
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
        let list = self.st.page == Page::Processes && self.st.ask.is_none();
        match k {
            VK_ESCAPE => {
                if self.st.ask.is_some() {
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
                    if !matches!(s.act, Act::Row(_) | Act::Toggle(_) | Act::Stay) && !all.contains(&s.act) {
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
            VK_RETURN | VK_SPACE if !self.st.typing => {
                if let Some(a) = self.st.focus.clone().filter(|f| self.spots.iter().any(|s| s.act == *f)) {
                    self.act(a);
                }
            }
            _ if self.st.ask.is_some() => {}
            VK_1 if ctrl => self.act(Act::Page(Page::Processes)),
            VK_2 if ctrl => self.act(Act::Page(Page::Performance)),
            VK_3 if ctrl => self.act(Act::Page(Page::Startup)),
            VK_F if ctrl && list => self.act(Act::Search),
            VK_F5 => {
                self.ask();
                if self.st.page == Page::Startup {
                    self.order(Order::Startup);
                }
            }
            VK_DELETE if list && !self.st.typing => self.act(Act::End),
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
        let all: Vec<(usize, RowKey)> = self.st.rows.iter().enumerate().filter_map(|(i, r)| Some((i, key(r)?))).collect();
        if all.is_empty() {
            return;
        }
        let now = self.st.chosen.as_ref().and_then(|c| all.iter().position(|(_, k)| k == c));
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
        let (i, k) = all[to as usize].clone();
        self.st.chosen = Some(k);
        self.st.typing = false;
        let (y, h) = processes::place(&self.st.rows, i);
        if y < self.st.scroll {
            self.scroll_to(y);
        } else if y + h > self.st.scroll + self.port.h {
            self.scroll_to(y + h - self.port.h);
        }
        self.dirty = true;
    }

    fn char(&mut self, c: u16) {
        if self.st.page != Page::Processes || self.st.ask.is_some() {
            return;
        }
        let whole = match (self.half.take(), c) {
            (_, 0xd800..=0xdbff) => {
                self.half = Some(c);
                return;
            }
            (Some(a), _) => char::decode_utf16([a, c]).next().and_then(|r| r.ok()),
            (None, _) => char::from_u32(c as u32),
        };
        let Some(ch) = whole else { return };
        match ch {
            '\u{8}' => {
                self.st.view.query.pop();
            }
            // Ctrl+Backspace.
            '\u{7f}' => self.st.view.query.clear(),
            ' ' if !self.st.typing => return,
            ch if ch.is_control() => return,
            ch => {
                // Typing anywhere on the page searches.
                self.st.typing = true;
                self.st.focus = None;
                self.st.view.query.push(ch);
            }
        }
        self.st.scroll = 0.0;
        self.sort();
        self.dirty = true;
    }

    fn paint(&mut self) {
        if self.gfx.recover() {
            self.dirty = true;
        }
        // At most twice: a list that got shorter may leave us scrolled too far.
        for _ in 0..2 {
            if !std::mem::take(&mut self.dirty) || unsafe { IsIconic(self.h) }.as_bool() {
                return;
            }
            let (w, h) = win::size(self.h);
            let mut out = (vec![], Rect::default(), 0.0, vec![]);
            let done = self.layer.paint(w, h, win::scale(self.h), |p| {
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
        }
    }
}

pub fn failed(e: &windows::core::Error) {
    unsafe { MessageBoxW(None, &HSTRING::from(e.to_string()), w!("Tác vụ"), MB_ICONERROR) };
}
