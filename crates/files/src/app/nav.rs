//! Going places: tabs, back and forward, reading folders, watching the one that shows, and searching below it.
use super::{App, Msg};
use crate::os::read::{read, ReadError};
use crate::os::util::{worker, Com};
use crate::os::watch::{watch, Change, Watcher};
use crate::screen;
use crate::state::{Folder, Search};
use crate::words::w;
use crate::{os::menu, win};
use files_core::entry::Entry;
use files_core::fold::Query;
use files_core::path::{self, Place};
use files_core::select::Selection;
use files_core::sort::{Key, Order};
use files_core::tabs::Closed;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The most results a search keeps.
const MOST_HITS: usize = 5000;

/// Ends a watcher away from the window: it waits for its thread, which may be waiting for a slow disk.
pub fn let_go(w: Watcher) {
    let _ = worker("unwatch", Com::Shared, move || drop(w));
}

/// Walks a folder and those in it, passing on the names that match. Links are not followed.
fn walk(top: String, query: Query, hidden: bool, cancel: &AtomicBool, mut tell: impl FnMut(Vec<(String, Entry)>)) -> bool {
    let mut stack = vec![top];
    let mut found = Vec::new();
    let mut count = 0;
    let mut told = Instant::now();
    while let Some(dir) = stack.pop() {
        if cancel.load(Relaxed) {
            return false;
        }
        let mut below = Vec::new();
        // A folder that cannot be read is passed over.
        let _ = read(&dir, cancel, |batch| {
            for e in batch {
                if e.flags.hidden && !hidden {
                    continue;
                }
                if e.is_dir() && !e.flags.link {
                    below.push(path::join(&dir, &e.name));
                }
                if count < MOST_HITS && query.matches(&e.name) {
                    count += 1;
                    found.push((dir.clone(), e));
                }
            }
        });
        stack.extend(below.into_iter().rev());
        if !found.is_empty() && (found.len() >= 200 || told.elapsed() > Duration::from_millis(150)) {
            tell(std::mem::take(&mut found));
            told = Instant::now();
        }
        if count >= MOST_HITS {
            break;
        }
    }
    if !found.is_empty() {
        tell(found);
    }
    count >= MOST_HITS
}

impl App {
    /// Remembers what has the focus before the place or the tab is left.
    fn leave(&mut self) {
        let focus = self.st.folder().sel.focused().map(str::to_string);
        self.st.tabs.active_mut().focus = focus;
    }

    pub(super) fn go(&mut self, place: Place) {
        if place == Place::Bin {
            return self.recycle_bin();
        }
        if !self.settle_rename() {
            return;
        }
        self.leave();
        if self.st.tabs.active_mut().go(place) {
            self.entered();
        }
    }

    pub(super) fn recycle_bin(&mut self) {
        if !menu::open(self.window, &["shell:RecycleBinFolder".to_string()]) {
            self.say(w(self.st.lang()).open_failed, false);
        }
    }

    pub(super) fn history(&mut self, how: fn(&mut files_core::tabs::Tab) -> bool) {
        if !self.settle_rename() {
            return;
        }
        self.leave();
        if how(self.st.tabs.active_mut()) {
            self.entered();
        }
    }

    /// Downloads are looked at newest first.
    pub(super) fn usual_order(&mut self) {
        let newest = Order { key: Key::Modified, down: true, folders_first: false };
        let downloads = self.st.dir().is_some_and(|d| self.st.known.iter().any(|(k, p)| *k == crate::os::places::Place::Downloads && path::same(p, d)));
        let order = self.st.tabs.active().order;
        if downloads && order == Order::default() {
            self.st.tabs.active_mut().order = newest;
        } else if !downloads && order == newest {
            self.st.tabs.active_mut().order = Order::default();
        }
    }

    /// The active tab shows another place than before.
    pub(super) fn entered(&mut self) {
        self.st.field = None;
        self.st.rename = None;
        self.st.menu = None;
        self.usual_order();
        let f = self.st.folder_mut();
        f.query = Default::default();
        f.wanted = None;
        stop_search(f);
        self.load(false);
        self.show_tab();
    }

    /// What follows the active tab: the watcher, the title and all the panes.
    fn show_tab(&mut self) {
        self.asked.clear();
        self.asking.clear();
        if let Some(pool) = &self.pool {
            pool.keep(|_| false);
        }
        self.watch();
        win::set_title(self.window, &self.window_title());
        let _ = self.screen.hover(None);
        self.reflow = true;
        self.dirty = screen::ALL;
    }

    /// Reads the active tab's place. `keep` leaves what is shown until the new reading is complete.
    pub(super) fn load(&mut self, keep: bool) {
        let req = self.number();
        let place = self.st.place().clone();
        self.again = false;
        let f = self.st.folder_mut();
        f.cancel.store(true, Relaxed);
        f.cancel = Arc::new(AtomicBool::new(false));
        f.read = req;
        let cancel = f.cancel.clone();
        if !keep {
            f.set_entries(Vec::new());
            f.sel = Selection::new();
            f.error = None;
        }
        f.incoming = keep.then(Vec::new);
        f.loading = !keep;
        let Place::Dir(dir) = place else {
            f.loading = false;
            f.incoming = None;
            self.restore();
            return;
        };
        self.rearrange(true);
        let post = self.post.clone();
        let started = worker("read", Com::Shared, move || {
            let result = read(&dir, &cancel, |entries| post.send(Msg::Batch { req, entries }));
            post.send(Msg::ReadDone { req, result });
        });
        if started.is_err() {
            self.read_done(req, Err(ReadError::Other(0)));
        }
    }

    fn tab_of_read(&self, req: u64) -> Option<usize> {
        self.st.folders.iter().position(|f| f.read == req)
    }

    pub(super) fn batch(&mut self, req: u64, entries: Vec<Entry>) {
        let Some(at) = self.tab_of_read(req) else { return };
        let f = &mut self.st.folders[at];
        if let Some(incoming) = &mut f.incoming {
            incoming.extend(entries);
            return;
        }
        f.add(entries);
        // Ordering a large folder for every batch would take longer than reading it.
        let n = f.entries.len();
        if at == self.st.tabs.active_index() && (n < 2000 || n >= self.arranged * 2) {
            self.rearrange(true);
        }
    }

    pub(super) fn read_done(&mut self, req: u64, result: std::result::Result<(), ReadError>) {
        let Some(at) = self.tab_of_read(req) else { return };
        let f = &mut self.st.folders[at];
        f.loading = false;
        if let Some(incoming) = f.incoming.take() {
            f.set_entries(incoming);
        }
        f.error = result.err();
        if f.error.is_some() {
            f.set_entries(Vec::new());
        }
        if at != self.st.tabs.active_index() {
            return;
        }
        self.restore();
        if self.again {
            self.again = false;
            self.load(true);
        }
    }

    /// Orders what was read and puts the selection and the scroll back.
    fn restore(&mut self) {
        self.rearrange(true);
        let focus = self.st.tabs.active().focus.clone();
        let f = self.st.folder_mut();
        if f.sel.is_empty() && f.sel.focused().is_none() {
            if let Some(name) = focus.filter(|n| f.keys.contains(n)) {
                f.sel.only(&name);
            }
        }
        if let Some(r) = &self.st.rename {
            if !self.st.folder().keys.contains(&r.key) {
                self.st.rename = None;
                self.st.field = None;
            }
        }
        self.select_wanted();
    }

    /// Selects what a job or a paste was waiting for, once it shows.
    fn select_wanted(&mut self) {
        let Some((name, rename)) = self.st.folder().wanted.clone() else { return };
        let f = self.st.folder();
        let Some(row) = f.keys.iter().position(|k| files_core::fold::fold(k) == files_core::fold::fold(&name)) else { return };
        let f = self.st.folder_mut();
        f.wanted = None;
        let key = f.keys[row].clone();
        f.sel.only(&key);
        self.reveal(row);
        if rename {
            self.start_rename();
        }
    }

    fn watch(&mut self) {
        let dir = self.st.dir().map(str::to_string);
        if self.watched == dir && self.watcher.is_some() {
            return;
        }
        if let Some(old) = self.watcher.take() {
            let_go(old);
        }
        self.watched = dir.clone();
        let req = self.watching.ask();
        let Some(dir) = dir else { return };
        let post = self.post.clone();
        let _ = worker("watch", Com::Shared, move || {
            let changes = post.clone();
            let watcher = watch(&dir, move |change| changes.send(Msg::Watch { req, change }));
            post.send(Msg::Watching { req, watcher });
        });
    }

    pub(super) fn changed(&mut self, req: u64, change: Change) {
        if !self.watching.is(req) {
            return;
        }
        match change {
            Change::Changed => self.refresh(),
            Change::Gone => {
                let f = self.st.folder_mut();
                f.cancel.store(true, Relaxed);
                f.read = 0;
                f.loading = false;
                f.incoming = None;
                f.set_entries(Vec::new());
                f.error = Some(ReadError::NotFound);
                if let Some(old) = self.watcher.take() {
                    let_go(old);
                }
                self.rearrange(true);
            }
        }
    }

    /// Reads the folder again without losing the selection or the scroll.
    pub(super) fn refresh(&mut self) {
        let f = self.st.folder();
        if f.search.is_some() {
            return;
        }
        if f.loading || f.incoming.is_some() {
            self.again = true;
        } else if f.error.is_some() {
            self.load(false);
            self.watch();
        } else {
            self.load(true);
        }
    }

    pub(super) fn new_tab(&mut self, place: Place, switch: bool) {
        if place == Place::Bin {
            return self.recycle_bin();
        }
        if switch && !self.settle_rename() {
            return;
        }
        if switch {
            self.leave();
        }
        self.st.tabs.open(place, switch);
        self.st.folders.push(Folder::default());
        if switch {
            self.entered();
        } else {
            self.dirty |= screen::TOP_PANE;
        }
    }

    /// Another tab became the active one.
    fn switched(&mut self) {
        self.st.field = None;
        self.st.rename = None;
        self.st.menu = None;
        self.again = false;
        let f = self.st.folder();
        // A tab opened behind has not been read; the others are only brought up to date.
        if f.search.is_none() {
            let unread = f.read == 0 || f.loading || f.error.is_some();
            self.load(!unread);
        }
        self.rearrange(true);
        self.show_tab();
    }

    pub(super) fn switch_tab(&mut self, to: usize) {
        if to == self.st.tabs.active_index() || to >= self.st.tabs.len() || !self.settle_rename() {
            return;
        }
        self.leave();
        self.st.tabs.switch(to);
        self.switched();
    }

    pub(super) fn cycle_tab(&mut self, backwards: bool) {
        let n = self.st.tabs.len();
        let to = (self.st.tabs.active_index() + if backwards { n - 1 } else { 1 }) % n;
        self.switch_tab(to);
    }

    pub(super) fn close_tab(&mut self, at: usize) {
        let was = self.st.tabs.active_index();
        if at == was && !self.settle_rename() {
            return;
        }
        match self.st.tabs.close(at) {
            Closed::Window => self.close(),
            Closed::Nothing => {}
            Closed::Tab => {
                let gone = self.st.folders.remove(at);
                gone.cancel.store(true, Relaxed);
                if let Some(s) = gone.search {
                    s.cancel.store(true, Relaxed);
                }
                if at == was {
                    self.switched();
                } else {
                    self.dirty |= screen::TOP_PANE;
                }
            }
        }
    }

    pub(super) fn reopen_tab(&mut self) {
        if !self.st.tabs.can_reopen() || !self.settle_rename() {
            return;
        }
        self.leave();
        if self.st.tabs.reopen() {
            let at = self.st.tabs.active_index();
            self.st.folders.insert(at, Folder::default());
            // The place came back with its scroll and focus.
            self.load(false);
            self.show_tab();
        }
    }

    pub(super) fn move_tab(&mut self, from: usize, to: usize) -> bool {
        if !self.st.tabs.move_tab(from, to) {
            return false;
        }
        let f = self.st.folders.remove(from);
        self.st.folders.insert(to, f);
        self.dirty |= screen::TOP_PANE;
        true
    }

    /// The text in the search field changed: the folder is filtered as it is typed.
    pub(super) fn query_changed(&mut self) {
        let f = self.st.folder_mut();
        if f.search.is_some() {
            stop_search(f);
            self.load(false);
        }
        self.st.tabs.active_mut().scroll = 0.0;
        self.rearrange(false);
        self.dirty |= screen::TOP_PANE;
    }

    pub(super) fn clear_search(&mut self) {
        let f = self.st.folder_mut();
        if f.query.text.is_empty() && f.search.is_none() {
            return;
        }
        f.query = Default::default();
        self.query_changed();
    }

    /// Looks in the folders below too.
    pub(super) fn search_deeper(&mut self) {
        let Some(dir) = self.st.dir().map(str::to_string) else { return };
        let text = self.st.folder().query.text.clone();
        if Query::new(&text).is_empty() {
            return;
        }
        let req = self.number();
        let hidden = self.st.config.hidden;
        let cancel = Arc::new(AtomicBool::new(false));
        let f = self.st.folder_mut();
        f.cancel.store(true, Relaxed);
        f.read = 0;
        f.loading = false;
        f.incoming = None;
        f.error = None;
        stop_search(f);
        f.set_entries(Vec::new());
        f.sel = Selection::new();
        f.search = Some(Search { req, running: true, full: false, cancel: cancel.clone() });
        self.st.tabs.active_mut().scroll = 0.0;
        self.rearrange(true);
        let post = self.post.clone();
        let started = worker("search", Com::Shared, move || {
            let full = walk(dir, Query::new(&text), hidden, &cancel, |hits| post.send(Msg::Hits { req, hits }));
            post.send(Msg::SearchDone { req, full });
        });
        if started.is_err() {
            self.search_done(req, false);
        }
    }

    fn tab_of_search(&self, req: u64) -> Option<usize> {
        self.st.folders.iter().position(|f| f.search.as_ref().is_some_and(|s| s.req == req))
    }

    pub(super) fn hits(&mut self, req: u64, hits: Vec<(String, Entry)>) {
        let Some(at) = self.tab_of_search(req) else { return };
        let f = &mut self.st.folders[at];
        for (dir, e) in hits {
            f.from.push(dir);
            f.add(vec![e]);
        }
        if at == self.st.tabs.active_index() {
            self.rearrange(true);
        }
    }

    pub(super) fn search_done(&mut self, req: u64, full: bool) {
        let Some(at) = self.tab_of_search(req) else { return };
        if let Some(s) = &mut self.st.folders[at].search {
            s.running = false;
            s.full = full;
        }
        if at == self.st.tabs.active_index() {
            self.rearrange(true);
            let words = w(self.st.lang());
            self.say(if full { words.search_full } else { words.searched }, false);
        }
    }
}

fn stop_search(f: &mut Folder) {
    if let Some(s) = f.search.take() {
        s.cancel.store(true, Relaxed);
    }
}
