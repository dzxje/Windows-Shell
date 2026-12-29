//! The program: what happened goes in, the state changes, and the window is painted again if it has to be.
use crate::state::State;
use crate::sys::personal;
use crate::view::{self, Layout, Ui};
use crate::worker::{self, News, Order, Tell};
use files_core::text::Lang;
use settings::catalog::{entry, Page, LINKS};
use settings::config::Change;
use settings::facts::Sound;
use settings::page::{Act, Block};
use settings::search::search;
use smooth_platform::audio;
use smooth_shapes::Rect;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use takeover::Part;
use window::canvas::{self, Canvas, Typed};
use window::look::Look;
use window::ui::Spot;
use window::win::{self, Ev, Program};
use windows::core::{w, Result, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: win::Class = win::Class { name: w!("WindowsShellSettings"), least: (720.0, 460.0), first: (980.0, 680.0) };
const LANGUAGE: &str = "settings-language.txt";
/// The repository this copy comes from.
const SOURCE: &str = "https://github.com/dzxje/Windows-Shell";
/// How far one notch of the wheel goes.
const NOTCH: f32 = 72.0;

struct App {
    h: HWND,
    canvas: Canvas,
    orders: Sender<Order>,
    tell: Tell,
    news: Receiver<News>,
    /// The shell's sound thread, started the first time the sound page is opened. It sleeps until Windows has news.
    audio: Option<Sender<audio::Cmd>>,
    st: State,
    spots: Vec<Spot<Act>>,
    port: Rect,
    tall: f32,
    layout: Layout,
    dirty: bool,
    typed: Typed,
    /// The slider the mouse holds.
    drag: Option<Rect>,
    /// Bring this setting into view at the next paint.
    jump: Option<&'static str>,
    /// Bring what has the keyboard into view at the next paint.
    follow: bool,
}

pub fn run(page: Page, lang: Option<Lang>) -> Result<()> {
    // Has to live as long as the thread.
    let _queue = canvas::start_thread()?;
    let kept = if canvas::kept_english(LANGUAGE) { Lang::En } else { Lang::Vi };
    let look = Look::of_windows();
    let st = State { page, lang: lang.unwrap_or(kept), look, ..Default::default() };
    let h = win::create(&CLASS, st.t("Cài đặt", "Settings"))?;
    win::dress(h, look.pal.dark, look.clear);
    let canvas = Canvas::new(h)?;
    let (orders, tell, news) = worker::start(h);
    let mut app = App {
        h,
        canvas,
        orders,
        tell,
        news,
        audio: None,
        st,
        spots: vec![],
        port: Rect::default(),
        tall: 0.0,
        layout: Layout::default(),
        dirty: true,
        typed: Typed::default(),
        drag: None,
        jump: None,
        follow: false,
    };
    app.order(Order::Machine);
    app.order(Order::Read);
    app.listen();
    app.paint();
    // The program goes before the thread's queue does.
    win::run(h, Box::new(app));
    Ok(())
}

pub fn failed(e: &windows::core::Error) {
    unsafe { MessageBoxW(None, &HSTRING::from(e.to_string()), w!("Cài đặt"), MB_ICONERROR) };
}

impl Program for App {
    fn covers(&self, x: f32, y: f32) -> bool {
        self.at(x, y).is_some()
    }

    fn on(&mut self, ev: Ev) {
        match ev {
            Ev::Move(x, y) => {
                if let Some(line) = self.drag {
                    self.slide(line, x);
                    return;
                }
                let over = self.at(x, y).map(|s| s.act.clone()).filter(|a| !matches!(a, Act::Read(_)));
                if over != self.st.hover {
                    self.st.hover = over;
                    self.dirty = true;
                }
            }
            Ev::Leave => self.dirty |= self.st.hover.take().is_some(),
            Ev::Press(x, y, _) => {
                let spot = self.at(x, y).map(|s| (s.act.clone(), s.r));
                self.dirty = true;
                self.st.focus = None;
                self.st.found = None;
                self.st.typing = false;
                if let Some((Act::Volume, line)) = spot {
                    self.drag = Some(line);
                    self.slide(line, x);
                }
                self.st.down = spot.map(|s| s.0);
            }
            Ev::Release(x, y) => {
                let on = self.at(x, y).map(|s| s.act.clone());
                let down = self.st.down.take();
                self.drag = None;
                self.dirty = true;
                if let Some(a) = down.filter(|d| Some(d) == on.as_ref()) {
                    self.act(a);
                }
            }
            // Comes before the release of every click, so only the drag ends here.
            Ev::Lost => self.drag = None,
            Ev::Wheel(n) if !self.st.ask => self.scroll_to(self.st.scroll - n * NOTCH),
            Ev::Wheel(_) | Ev::Right(..) => {}
            Ev::Key(k, ctrl, shift) => self.key(k, ctrl, shift),
            Ev::Char(c) => self.char(c),
            Ev::Tick => {}
            Ev::Once => {
                self.st.note = None;
                self.dirty = true;
            }
            Ev::News => self.read_news(),
            Ev::Size => {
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
                // Somebody may have changed the colours elsewhere.
                if self.st.page == Page::Look {
                    self.order(Order::Read);
                }
            }
            // Back from somewhere else, where things may have been changed.
            Ev::Active(on) => {
                self.st.inactive = !on;
                self.dirty = true;
                if on {
                    self.order(Order::Read);
                }
            }
            Ev::Display => self.dirty = true,
            Ev::Invoke(a) => {
                // Only what is on the screen now.
                if let Some(a) = a.downcast_ref::<Act>().filter(|a| self.spots.iter().any(|s| s.act == **a)).cloned() {
                    self.dirty = true;
                    self.act(a);
                }
            }
            Ev::Focus(a) => {
                if let Some(a) = a.downcast_ref::<Act>() {
                    self.focus(a.clone());
                }
            }
        }
    }

    fn paint(&mut self) {
        if self.canvas.gfx.recover() {
            self.dirty = true;
        }
        // A few times at most: a jump moves the page, and a page that got shorter may leave us scrolled too far.
        for _ in 0..3 {
            if !std::mem::take(&mut self.dirty) || unsafe { IsIconic(self.h) }.as_bool() {
                return;
            }
            let blocks = self.st.blocks();
            self.keep_focus(&blocks);
            let mut out = (vec![], Rect::default(), 0.0, Layout::default());
            let done = self.canvas.paint(self.h, |p| {
                let mut ui = Ui::new(p, &self.st);
                let layout = view::draw(&mut ui, &blocks);
                out = (std::mem::take(&mut ui.spots), ui.port, ui.tall, layout);
            });
            if done.is_err() {
                return;
            }
            (self.spots, self.port, self.tall, self.layout) = out;
            if let Some(key) = self.jump.take() {
                self.arrive(&blocks, key);
            }
            if std::mem::take(&mut self.follow) {
                self.reveal(&blocks);
            }
            self.scroll_to(self.st.scroll);
            if !self.dirty {
                window::uia::publish(self.h, self.st.t("Cài đặt", "Settings"), win::scale(self.h), &self.spots, self.st.focus.as_ref());
            }
        }
    }
}

impl App {
    fn order(&self, o: Order) {
        let _ = self.orders.send(o);
    }
    fn at(&self, x: f32, y: f32) -> Option<&Spot<Act>> {
        self.spots.iter().rev().find(|s| s.r.contains(x, y))
    }
    fn note(&mut self, s: &str) {
        self.st.note = Some(s.into());
        window::uia::announce(s);
        win::once(self.h, 5000);
        self.dirty = true;
    }

    /// Starts the sound thread of the shell for the sound page. It cannot be ended again, so there is only ever one.
    fn listen(&mut self) {
        if self.st.page == Page::Sound && self.audio.is_none() {
            // It says nothing on a computer without an output.
            self.order(Order::Sound);
            let tell = self.tell.clone();
            self.audio = Some(audio::start(Arc::new(move |s: audio::Sound| {
                let devices = s.devices.into_iter().map(|d| (d.id, d.name)).collect();
                tell.tell(News::Sound(Sound { volume: s.volume, muted: s.muted, devices, device: s.device }));
            })));
        }
    }

    fn go(&mut self, page: Page) {
        self.st.page = page;
        self.st.query.clear();
        self.st.scroll = 0.0;
        self.st.typing = false;
        self.st.found = None;
        self.listen();
        self.order(Order::Read);
        self.dirty = true;
    }

    /// A switch that has moved means the opposite now; the keyboard stays on it.
    fn keep_focus(&mut self, blocks: &[Block]) {
        let Some(focus) = &self.st.focus else { return };
        let there = |a: &Act| blocks.iter().any(|b| matches!(b, Block::Row(r) if r.acts().contains(a)));
        if let Some(other) = focus.flipped().filter(|o| !there(focus) && there(o)) {
            self.st.focus = Some(other);
        }
    }

    /// The setting the search led to is on the screen now; give it the keyboard.
    fn arrive(&mut self, blocks: &[Block], key: &'static str) {
        let Some(i) = blocks.iter().position(|b| matches!(b, Block::Row(r) if r.key == Some(key))) else { return };
        if let Block::Row(r) = &blocks[i] {
            self.st.focus = r.acts().into_iter().next();
        }
        let (y, h) = self.layout.places[i];
        self.st.scroll = (y - (self.port.h - h) / 2.0).min(self.tall - self.port.h).max(0.0);
        self.dirty = true;
    }

    /// Scroll so that what has the keyboard can be seen.
    fn reveal(&mut self, blocks: &[Block]) {
        let Some(focus) = &self.st.focus else { return };
        let Some(i) = blocks.iter().position(|b| matches!(b, Block::Row(r) if r.acts().contains(focus))) else { return };
        let (y, h) = self.layout.places[i];
        if y < self.st.scroll {
            self.scroll_to(y);
        } else if y + h > self.st.scroll + self.port.h {
            self.scroll_to(y + h - self.port.h);
        }
    }

    fn scroll_to(&mut self, y: f32) {
        let y = y.min(self.tall - self.port.h).max(0.0);
        if y != self.st.scroll {
            self.st.scroll = y;
            self.dirty = true;
        }
    }

    fn focus(&mut self, a: Act) {
        self.st.typing = a == Act::Search;
        self.st.focus = Some(a);
        self.follow = true;
        self.dirty = true;
    }

    fn slide(&mut self, line: Rect, x: f32) {
        let value = ((x - line.x) / line.w.max(1.0)).clamp(0.0, 1.0);
        // Many in a row are fine: the worker takes the latest.
        self.order(Order::Volume(value));
    }

    fn volume_step(&mut self, by: i8) {
        if let Some(s) = &self.st.facts.sound {
            let value = ((s.volume * 100.0).round() + f32::from(by)) / 100.0;
            self.order(Order::Volume(value.clamp(0.0, 1.0)));
        }
    }

    fn read_news(&mut self) {
        while let Ok(n) = self.news.try_recv() {
            self.dirty = true;
            match n {
                News::Machine(m) => self.st.facts.machine = Some(m),
                News::Parts(p) => self.st.facts.parts = Some(*p),
                News::FilesConfig(c) => self.st.facts.files_config = c,
                News::Looks(l) => self.st.facts.looks = Some(l),
                News::Sound(s) => self.st.facts.sound = Some(s),
                News::Level(volume, muted) => {
                    if let Some(s) = &mut self.st.facts.sound {
                        (s.volume, s.muted) = (volume, muted);
                    }
                }
                News::Left(left) => self.st.facts.left = left,
                News::Failed(what, why) => {
                    let what = self.st.t(what[0], what[1]);
                    let s = if why.is_empty() { what.to_string() } else { format!("{what}: {why}") };
                    self.note(&s);
                }
            }
        }
    }

    fn act(&mut self, a: Act) {
        self.dirty = true;
        match a {
            Act::Page(p) => self.go(p),
            Act::Search => {
                self.st.typing = true;
                self.st.focus = Some(Act::Search);
            }
            Act::ClearSearch => {
                self.st.query.clear();
                self.st.scroll = 0.0;
            }
            Act::Jump(key) => {
                let page = entry(key).map(|e| e.page).or_else(|| LINKS.iter().any(|l| l.uri == key).then_some(Page::System));
                if let Some(page) = page {
                    self.go(page);
                    self.st.found = Some(key);
                    self.st.focus = None;
                    self.jump = Some(key);
                }
            }
            Act::Language => self.language(self.st.lang == Lang::Vi),
            Act::English(on) => self.language(on),
            Act::ShellStart => self.order(Order::ShellStart),
            Act::ShellQuit => self.order(Order::ShellQuit),
            Act::ShellSettings => self.order(Order::ShellSettings),
            Act::ShellAutostart(on) => self.order(Order::Autostart(on)),
            Act::OpenFiles => self.order(Order::Open("files.exe")),
            Act::OpenTasks => self.order(Order::Open("tasks.exe")),
            Act::Default(true) => {
                self.st.typing = false;
                self.st.ask = true;
                self.st.focus = Some(Act::Cancel);
            }
            Act::Default(false) => self.order(Order::Default(Part::Folders, false)),
            Act::WinE(on) => self.order(Order::Default(Part::WinE, on)),
            Act::Restore => self.order(Order::Restore),
            Act::Confirm => {
                if std::mem::take(&mut self.st.ask) {
                    self.order(Order::Default(Part::Folders, true));
                }
                self.st.focus = None;
            }
            Act::Cancel => {
                self.st.ask = false;
                self.st.focus = None;
            }
            Act::View { grid } => self.order(Order::Files(Change::Grid(grid))),
            Act::Details(on) => self.order(Order::Files(Change::Details(on))),
            Act::Hidden(on) => self.order(Order::Files(Change::Hidden(on))),
            Act::FilesEnglish(on) => self.order(Order::Files(Change::English(on))),
            Act::AppsDark(on) => self.order(Order::Look(personal::Value::AppsDark, on)),
            Act::SystemDark(on) => self.order(Order::Look(personal::Value::SystemDark, on)),
            Act::Transparency(on) => self.order(Order::Look(personal::Value::Transparency, on)),
            Act::Buttons(on) => self.order(Order::Buttons(on)),
            Act::ButtonsAll => self.order(Order::ButtonsAll),
            Act::Mute(on) => self.order(Order::Mute(on)),
            Act::VolumeStep(by) => self.volume_step(by),
            Act::Device(id) => {
                if let Some(audio) = &self.audio {
                    let _ = audio.send(audio::Cmd::Device(id.clone()));
                    self.order(Order::Device(id));
                }
            }
            Act::Link(uri) => self.order(Order::Address(uri)),
            Act::Source => self.order(Order::Address(SOURCE)),
            Act::Uninstall => self.order(Order::Uninstall),
            Act::Volume | Act::Stay | Act::Read(_) => {}
            Act::Minimize => {
                let _ = unsafe { ShowWindow(self.h, SW_MINIMIZE) };
            }
            Act::Maximize => {
                let _ = unsafe { ShowWindow(self.h, if self.st.maximized { SW_RESTORE } else { SW_MAXIMIZE }) };
            }
            Act::Close => {
                let _ = unsafe { PostMessageW(Some(self.h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
        }
    }

    fn language(&mut self, english: bool) {
        self.st.lang = if english { Lang::En } else { Lang::Vi };
        let _ = unsafe { SetWindowTextW(self.h, &HSTRING::from(self.st.t("Cài đặt", "Settings"))) };
        canvas::keep_language(LANGUAGE, english);
    }

    /// Everything that can have the keyboard, in the order Tab takes it, whether or not it is scrolled into view.
    fn order_of_tab(&self) -> Vec<Act> {
        if self.st.ask {
            return vec![Act::Cancel, Act::Confirm];
        }
        let mut all = vec![Act::Search];
        if !self.st.query.is_empty() {
            all.push(Act::ClearSearch);
        }
        all.extend(Page::ALL.into_iter().map(Act::Page));
        all.push(Act::Language);
        for b in self.st.blocks() {
            if let Block::Row(r) = b {
                all.extend(r.acts());
            }
        }
        all.extend([Act::Close, Act::Minimize, Act::Maximize]);
        all
    }

    /// Tab goes through everything and around; the arrows stop at the ends.
    fn step(&mut self, back: bool, wrap: bool) {
        let all = self.order_of_tab();
        let n = all.len();
        let now = self.st.focus.as_ref().and_then(|f| all.iter().position(|a| a == f));
        let next = match (now, back) {
            (Some(i), false) if i + 1 < n => i + 1,
            (Some(i), true) if i > 0 => i - 1,
            (Some(i), _) if !wrap => i,
            (Some(_), false) | (None, false) => 0,
            (Some(_), true) | (None, true) => n - 1,
        };
        let next = all[next].clone();
        self.focus(next);
    }

    fn key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) {
        let slider = self.st.focus == Some(Act::Volume) && !self.st.ask;
        match k {
            VK_ESCAPE => {
                if self.st.ask {
                    self.act(Act::Cancel);
                } else if !self.st.query.is_empty() {
                    self.act(Act::ClearSearch);
                }
                self.st.typing = false;
                self.st.focus = None;
                self.st.found = None;
                self.dirty = true;
            }
            VK_TAB if !ctrl => self.step(shift, true),
            // While typing, Enter takes the first result.
            VK_RETURN if self.st.typing && !self.st.query.trim().is_empty() => {
                if let Some(first) = search(&self.st.query).first() {
                    self.act(Act::Jump(first.key));
                }
            }
            VK_RETURN | VK_SPACE if !self.st.typing => {
                let order = self.order_of_tab();
                if let Some(a) = self.st.focus.clone().filter(|f| order.contains(f)) {
                    self.act(a);
                }
            }
            _ if self.st.ask => {
                if matches!(k, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) {
                    self.step(matches!(k, VK_LEFT | VK_UP), true);
                }
            }
            VK_1 | VK_2 | VK_3 | VK_4 | VK_5 | VK_6 | VK_7 if ctrl => self.go(Page::ALL[usize::from(k.0 - VK_1.0)]),
            VK_F if ctrl => self.act(Act::Search),
            VK_F5 => self.order(Order::Read),
            // From the search field straight to what was found.
            VK_DOWN if self.st.typing && !self.st.query.trim().is_empty() => {
                if let Some(first) = search(&self.st.query).first() {
                    self.focus(Act::Jump(first.key));
                }
            }
            VK_DOWN => self.step(false, false),
            VK_UP => self.step(true, false),
            VK_LEFT if slider => self.volume_step(-2),
            VK_RIGHT if slider => self.volume_step(2),
            VK_HOME if slider => self.order(Order::Volume(0.0)),
            VK_END if slider => self.order(Order::Volume(1.0)),
            VK_LEFT if !self.st.typing => self.step(true, false),
            VK_RIGHT if !self.st.typing => self.step(false, false),
            VK_HOME if !self.st.typing => self.scroll_to(0.0),
            VK_END if !self.st.typing => self.scroll_to(self.tall),
            VK_PRIOR => self.scroll_to(self.st.scroll - self.port.h),
            VK_NEXT => self.scroll_to(self.st.scroll + self.port.h),
            _ => {}
        }
    }

    fn char(&mut self, c: u16) {
        if self.st.ask {
            return;
        }
        let Some(ch) = self.typed.take(c) else { return };
        match ch {
            '\u{8}' => {
                self.st.query.pop();
            }
            // Ctrl+Backspace.
            '\u{7f}' => self.st.query.clear(),
            ' ' if !self.st.typing => return,
            ch if ch.is_control() => return,
            // Typing anywhere searches.
            ch => self.st.query.push(ch),
        }
        self.st.typing = true;
        self.st.focus = None;
        self.st.found = None;
        self.st.scroll = 0.0;
        self.dirty = true;
    }
}
