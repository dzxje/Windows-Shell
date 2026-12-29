//! The one window at work: it takes what happened in the window and what the workers answer, changes the state, and
//! paints what that changed. Nothing here waits for a disk.
mod input;
mod keyboard;
mod nav;
mod ops;

use crate::look::{self, Config, Spot as Placement};
use crate::os::icons::{Pixels, Pool, Want};
use crate::os::jobs::{self, Done};
use crate::os::places::{self, Drive, Place as Known};
use crate::os::read::ReadError;
use crate::os::util::{hwnd, worker, Com, Post};
use crate::os::watch::{Change, Watcher};
use crate::os::zip::ZipError;
use crate::screen::{self, Screen};
use crate::state::{Act, Field, Role, Spot, State};
use crate::words::w;
use crate::{dnd, uia, win};
use files_core::entry::Entry;
use files_core::layout::{Flow, Line};
use files_core::path::Place;
use files_core::undo::{Stack, Ticket};
use smooth_compose::Bitmap;
use smooth_shapes::color::Palette;
use smooth_shapes::{rect, Rect};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use windows::core::*;
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The smallest the inside of the window gets.
pub const LEAST: (f32, f32) = (480.0, 420.0);

/// What a worker has to say.
pub enum Msg {
    Batch { req: u64, entries: Vec<Entry> },
    ReadDone { req: u64, result: std::result::Result<(), ReadError> },
    Hits { req: u64, hits: Vec<(String, Entry)> },
    SearchDone { req: u64, full: bool },
    Watching { req: u64, watcher: std::result::Result<Watcher, ReadError> },
    Watch { req: u64, change: Change },
    Places { known: Vec<(Known, String)>, drives: Vec<Drive> },
    Picture { id: u64, pixels: Option<Arc<Pixels>> },
    Job { id: u64, event: jobs::Event },
    Packed { id: u64, result: std::result::Result<String, ZipError> },
    Opened(bool),
}

pub struct App {
    window: isize,
    st: State,
    screen: Screen,
    flow: Flow,
    /// The rows are to be laid out again.
    reflow: bool,
    dirty: u32,
    post: Post<Msg>,
    /// Numbers reads, searches, jobs and pictures.
    seq: u64,
    watching: Ticket,
    watcher: Option<Watcher>,
    watched: Option<String>,
    /// The folder changed while it was being read.
    again: bool,
    /// How many entries were there when a folder still coming in was last ordered.
    arranged: usize,
    pool: Option<Pool>,
    asked: HashMap<u64, Want>,
    asking: HashSet<Want>,
    undo: Stack<Done>,
    /// Jobs that paste what was cut.
    cut_jobs: HashSet<u64>,
    mouse: input::Mouse,
    /// The user is dragging these files out of the window, or is about to.
    out: Option<Vec<String>>,
    /// The jobs that fetch files which are only on loan.
    held: Vec<u64>,
}

impl App {
    fn new(window: isize, st: State) -> Result<App> {
        let scale = win::scale(window);
        let screen = Screen::new(window, &st, scale)?;
        let post: Post<Msg> = Post::new(window, win::WAKE);
        let answers = post.clone();
        let pool = Pool::new(move |id, pixels| answers.send(Msg::Picture { id, pixels })).ok();
        Ok(App {
            window,
            st,
            screen,
            flow: Flow::default(),
            reflow: true,
            dirty: screen::ALL,
            post,
            seq: 0,
            watching: Ticket::default(),
            watcher: None,
            watched: None,
            again: false,
            arranged: 0,
            pool,
            asked: HashMap::new(),
            asking: HashSet::new(),
            undo: Stack::new(50),
            cut_jobs: HashSet::new(),
            mouse: input::Mouse::default(),
            out: None,
            held: Vec::new(),
        })
    }

    fn number(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    /// Takes everything that is waiting, then paints once.
    fn drain(&mut self) {
        loop {
            while let Some(e) = win::next() {
                self.event(e);
            }
            let answers = self.post.take();
            if answers.is_empty() {
                break;
            }
            for m in answers {
                self.answer(m);
            }
        }
        if !self.held.is_empty() {
            self.held.retain(|id| self.st.jobs.iter().any(|j| j.id == *id));
            dnd::hold(!self.held.is_empty());
        }
        self.flush();
    }

    fn answer(&mut self, m: Msg) {
        match m {
            Msg::Batch { req, entries } => self.batch(req, entries),
            Msg::ReadDone { req, result } => self.read_done(req, result),
            Msg::Hits { req, hits } => self.hits(req, hits),
            Msg::SearchDone { req, full } => self.search_done(req, full),
            Msg::Watching { req, watcher } => {
                if self.watching.is(req) {
                    self.watcher = watcher.ok();
                } else if let Ok(old) = watcher {
                    nav::let_go(old);
                }
            }
            Msg::Watch { req, change } => self.changed(req, change),
            Msg::Places { known, drives } => {
                if !known.is_empty() {
                    self.st.known = known;
                }
                self.st.drives = drives;
                // The folder the window started in may turn out to be a known one.
                self.usual_order();
                self.rearrange(true);
                win::set_title(self.window, &self.window_title());
                self.dirty = screen::ALL;
            }
            Msg::Picture { id, pixels } => {
                if let Some(want) = self.asked.remove(&id) {
                    self.asking.remove(&want);
                    self.keep_picture(want, pixels);
                    self.dirty |= screen::LIST | screen::DETAILS;
                }
            }
            Msg::Job { id, event } => self.job_event(id, event),
            Msg::Packed { id, result } => self.packed(id, result),
            Msg::Opened(ok) => {
                if !ok {
                    self.say(w(self.st.lang()).open_failed, false);
                }
            }
        }
    }

    fn keep_picture(&mut self, want: Want, pixels: Option<Arc<Pixels>>) {
        // More than any window shows at once; what is still wanted is asked for again and comes from the pool's own store.
        if self.st.pictures.ready.len() > 1500 {
            self.st.pictures.ready.clear();
        }
        let bitmap = pixels.filter(|p| p.w > 0 && p.h > 0 && p.bgra.len() == p.w as usize * p.h as usize * 4).map(|p| Bitmap::new(p.w, p.h, p.bgra.clone()));
        self.st.pictures.ready.insert(want, bitmap);
    }

    /// Asks for the pictures the last painting missed.
    fn pictures(&mut self) {
        let wanted = std::mem::take(&mut *self.st.pictures.wanted.borrow_mut());
        for want in wanted {
            if self.st.pictures.ready.contains_key(&want) || self.asking.contains(&want) {
                continue;
            }
            let id = self.number();
            let Some(pool) = &self.pool else { return };
            match pool.request(id, want.clone()) {
                Some(p) => {
                    self.keep_picture(want, Some(p));
                    self.dirty |= screen::LIST | screen::DETAILS;
                }
                None => {
                    self.asking.insert(want.clone());
                    self.asked.insert(id, want);
                }
            }
        }
    }

    fn window_title(&self) -> String {
        format!("{} \u{2014} {}", self.st.title(self.st.place()), w(self.st.lang()).app)
    }

    /// Orders the folder again after it, the order or the filter changed.
    fn rearrange(&mut self, resort: bool) {
        self.st.now = look::now();
        self.st.arrange(resort);
        self.arranged = self.st.folder().entries.len();
        self.reflow = true;
        self.dirty |= screen::CARD | screen::LIST | screen::DETAILS | screen::FLOAT;
    }

    /// Lays the rows out, if they changed since they last were.
    fn layout(&mut self) {
        if self.reflow {
            self.flow = self.st.flow();
            self.reflow = false;
            self.dirty |= screen::LIST;
        }
    }

    fn view_height(&self) -> f32 {
        self.st.body().h
    }

    /// Paints what changed and tells Windows where things are.
    fn flush(&mut self) {
        if self.st.size.0 <= 0.0 || self.st.size.1 <= 0.0 {
            return;
        }
        // Twice: pictures the pool still had arrive at once.
        for _ in 0..2 {
            if self.dirty == 0 && !self.reflow {
                break;
            }
            self.st.now = look::now();
            if self.reflow {
                self.flow = self.st.flow();
                self.reflow = false;
                self.dirty |= screen::LIST;
                if !self.st.folder().loading {
                    let view = self.view_height();
                    let scroll = self.flow.clamp(self.st.tabs.active().scroll, view);
                    self.st.tabs.active_mut().scroll = scroll;
                }
            }
            let dirty = std::mem::take(&mut self.dirty);
            if self.screen.paint(dirty, &self.st, &self.flow).is_err() {
                // The graphics device was lost; everything is painted again on the next occasion.
                let _ = self.screen.gfx.recover();
                let _ = self.screen.restyle(&self.st);
                if self.screen.paint(screen::ALL, &self.st, &self.flow).is_err() {
                    self.dirty = screen::ALL;
                    return;
                }
            }
            self.pictures();
        }
        self.after_paint();
    }

    /// The spots of the rows that show, for screen readers and the highlight.
    fn row_spots(&self) -> Vec<Spot> {
        let body = self.body_in_window();
        let scroll = self.st.tabs.active().scroll;
        let f = self.st.folder();
        let mut out = Vec::new();
        for l in self.flow.visible(scroll, scroll + body.h) {
            let Some((Line::Items { first, count }, _)) = self.flow.line(l) else { continue };
            for row in first..first + count {
                let (Some(cell), Some(e), Some(key)) = (self.flow.cell(row), f.entry(row), f.keys.get(row)) else { continue };
                let r = cell.offset(body.x, body.y - scroll);
                let top = r.y.max(body.y);
                let shown = rect(r.x, top, r.w, (r.bottom().min(body.bottom()) - top).max(0.0));
                out.push(Spot { r: shown, act: Act::Row(row), label: e.name.clone(), role: Role::Item(f.sel.is_selected(key)), glow: None });
            }
        }
        out
    }

    fn body_in_window(&self) -> Rect {
        let card = self.st.panes().card;
        self.st.body().offset(card.x, card.y)
    }

    fn after_paint(&mut self) {
        let k = self.screen.scale;
        let caret = self.screen.caret_at(&self.st);
        let _ = self.screen.place_caret(caret);
        if let Some(c) = caret {
            let r = c.scaled(k);
            win::ime_at(self.window, r.x as i32, r.y as i32, r.h as i32);
        }
        let px = |r: Rect| {
            let r = r.scaled(k);
            windows::Win32::Foundation::RECT { left: r.x.round() as i32, top: r.y.round() as i32, right: r.right().round() as i32, bottom: r.bottom().round() as i32 }
        };
        let mut hit = win::Hit { title: (files_core::layout::TITLE * k).round() as i32, blocked: self.st.menu.is_some(), min: ((LEAST.0 * k) as i32, (LEAST.1 * k) as i32), ..Default::default() };
        for s in self.screen.title_spots() {
            if s.act == Act::Maximise {
                hit.max = px(s.r);
            } else {
                hit.holes.push(px(s.r));
            }
        }
        win::set_hit(hit);
        let rows = self.row_spots();
        let f = self.st.folder();
        let focus = f.sel.focused().and_then(|k| f.keys.iter().position(|x| x == k)).map(Act::Row);
        uia::publish(self.window, k, self.screen.all_spots().chain(rows.iter()), focus.as_ref());
    }

    fn restyle(&mut self) {
        let look = look::read();
        if look == self.st.look {
            return;
        }
        self.st.look = look;
        self.st.pal = Palette::new(look.dark, look.accent, 0.92);
        win::set_dark(self.window, look.dark);
        let _ = self.screen.restyle(&self.st);
        self.dirty = screen::ALL;
    }

    /// The window changed size, in pixels.
    fn resize(&mut self, w: i32, h: i32, maximised: bool) {
        if w <= 0 || h <= 0 {
            return;
        }
        let scale = win::scale(self.window);
        let size = (w as f32 / scale, h as f32 / scale);
        if size == self.st.size && maximised == self.st.maximised && scale == self.screen.scale && self.mouse.sized {
            return;
        }
        self.mouse.sized = true;
        self.st.size = size;
        self.st.maximised = maximised;
        self.st.menu = None;
        if self.st.field == Some(Field::Search) && self.st.panes().search_w == 0.0 {
            self.st.field = None;
        }
        let _ = self.screen.resize(&self.st, w as f32, h as f32, scale);
        self.reflow = true;
        self.dirty = screen::ALL;
    }

    /// Saves what is remembered and ends the window; refuses while files are being worked on.
    fn close(&mut self) {
        if self.out.is_some() {
            return;
        }
        if !self.st.jobs.is_empty() {
            self.say(w(self.st.lang()).busy, false);
            return;
        }
        win::save_placement(self.window);
        self.st.config.save();
        dnd::revoke(self.window);
        win::destroy(self.window);
        // Nothing is painted after this.
        self.st.size = (0.0, 0.0);
    }

    /// A short note at the bottom, gone after a while.
    fn say(&mut self, text: &str, undo: bool) {
        self.st.toast = Some(crate::state::Toast { text: text.to_string(), undo });
        uia::announce(text);
        win::timer(self.window, if undo { 8000 } else { 5000 });
        self.dirty |= screen::FLOAT;
    }

    fn places(&self) {
        let post = self.post.clone();
        let _ = worker("places", Com::Apartment, move || {
            let known = places::known();
            let drives = places::drives(Duration::from_secs(3));
            post.send(Msg::Places { known, drives });
        });
    }
}

/// Where the window starts when no folder was given.
pub fn home() -> Place {
    std::env::var("USERPROFILE").ok().map_or(Place::Drives, Place::Dir)
}

fn dispatcher() -> Result<windows::System::DispatcherQueueController> {
    let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE };
    unsafe { CreateDispatcherQueueController(options) }
}

/// Opens the window and runs until it is closed.
/// `select` names something in `start` to be selected once it shows.
pub fn run(start: Place, select: Option<String>) -> Result<()> {
    // Also gives the thread its apartment; drag and drop and the clipboard need it.
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    let _queue = dispatcher()?;
    let config = Config::load();
    let look = look::read();
    let window = win::create(w(config.lang).app)?;
    win::set_dark(window, look.dark);
    let st = State::new(start, config, look);
    let app = Rc::new(RefCell::new(App::new(window, st)?));
    let saved = std::fs::read_to_string(look::data_dir().join("window.txt")).ok().and_then(|t| Placement::parse(&t));
    win::show(window, saved);
    {
        let mut a = app.borrow_mut();
        let (w, h) = win::client_size(window);
        let maximised = unsafe { IsZoomed(hwnd(window)) }.as_bool();
        a.resize(w, h, maximised);
        a.st.drives = places::drive_list();
        a.places();
        a.entered();
        a.st.folder_mut().wanted = select.map(|name| (name, false));
        a.flush();
    }
    let _ = unsafe { AddClipboardFormatListener(hwnd(window)) };
    let _ = dnd::register(window);
    let again = app.clone();
    // While Windows runs a loop of its own the program goes on from here; in the middle of its own work it does not.
    win::set_pump(move || {
        if let Ok(mut a) = again.try_borrow_mut() {
            a.drain();
        }
    });
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let out = app.try_borrow_mut().ok().and_then(|mut a| {
            a.drain();
            a.out.clone()
        });
        if let Some(paths) = out {
            // Returns when they are let go. Until then the program goes on through the pump, and shows what they are over.
            let _ = dnd::drag_out(window, &paths);
            let mut a = app.borrow_mut();
            a.drain();
            a.out = None;
            a.refresh();
            a.flush();
        }
    }
    // Let go of everything while the apartment and the queue are still there.
    win::set_pump(|| {});
    // The process is ending: nothing waits for the watcher's thread, which may be waiting for a slow disk.
    std::mem::forget(app.borrow_mut().watcher.take());
    Ok(())
}
