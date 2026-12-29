//! What the user asks to be done: with files, through Windows' own engine, and with the view.
use super::{App, Msg};
use crate::os::clip::{self, Effect};
use crate::os::jobs::{self, Control, How, Why, Work};
use crate::os::util::{worker, Com};
use crate::os::zip::{self, ZipError};
use crate::screen;
use crate::state::{Act, Field, Job, JobKind, Menu, Rename};
use crate::words::{invalid, w};
use crate::{menus, os::menu, win};
use files_core::names;
use files_core::path::{self, Place};
use files_core::sort::{Key, Order};
use files_core::tabs::View;
use smooth_core::edit::TextBox;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

/// The most files one Enter opens.
const MOST_OPENED: usize = 15;

impl App {
    pub(super) fn act(&mut self, act: Act) {
        match act {
            Act::None | Act::RenameField => {}
            Act::TabSelect(i) => self.switch_tab(i),
            Act::TabClose(i) => self.close_tab(i),
            Act::NewTab => {
                let here = self.st.place().clone();
                self.new_tab(here, true);
            }
            Act::Minimise => win::minimise(self.window),
            Act::Maximise => win::toggle_maximise(self.window),
            Act::CloseWindow => self.close(),
            Act::Back => self.history(files_core::tabs::Tab::back),
            Act::Forward => self.history(files_core::tabs::Tab::forward),
            Act::Up => self.history(files_core::tabs::Tab::up),
            Act::Go(place) => self.go(place),
            Act::EditPath | Act::PathField => self.edit_path(),
            Act::SearchField => {
                self.settle_rename();
                self.st.field = Some(Field::Search);
                self.dirty |= screen::TOP_PANE;
            }
            Act::ClearSearch => self.clear_search(),
            Act::View(view) => self.set_view(view),
            Act::SortMenu => self.sort_menu(),
            Act::SortBy(key) => {
                let mut order = self.st.tabs.active().order;
                // The second click on a column turns it round; a new column starts the way it is most looked at.
                order.down = if order.key == key { !order.down } else { matches!(key, Key::Modified | Key::Size) };
                order.key = key;
                self.set_order(order);
            }
            Act::SortDown(down) => {
                let mut order = self.st.tabs.active().order;
                order.down = down;
                self.set_order(order);
            }
            Act::ToggleDetails => {
                self.st.config.details = !self.st.config.details;
                self.st.config.save();
                self.reflow = true;
                self.dirty = screen::ALL;
            }
            Act::ToggleHidden => {
                self.st.config.hidden = !self.st.config.hidden;
                self.st.config.save();
                self.rearrange(false);
            }
            Act::RecycleBin => self.recycle_bin(),
            Act::Row(row) => self.select_row(row),
            Act::Open => self.open(),
            Act::OpenTab => {
                if let Some(p) = self.one_folder() {
                    self.new_tab(Place::Dir(p), true);
                }
            }
            Act::OpenWith => {
                if let Some(p) = self.st.selected_paths().first() {
                    menu::open_with(self.window, p);
                }
            }
            Act::Cut => self.put_on_clipboard(Effect::Cut),
            Act::Copy => self.put_on_clipboard(Effect::Copy),
            Act::Paste => self.paste(),
            Act::Rename => self.start_rename(),
            Act::Zip => self.compress(),
            Act::Unzip => self.extract(),
            Act::Delete => self.delete(false),
            Act::Properties => self.properties(),
            Act::WindowsMenu => {
                let at = (self.st.size.0 / 2.0, self.st.size.1 / 2.0);
                self.windows_menu(at);
            }
            Act::Terminal => {
                if let Some(dir) = self.one_folder().or_else(|| self.st.dir().map(str::to_string)) {
                    if !menu::terminal_here(&dir) {
                        self.say(w(self.st.lang()).open_failed, false);
                    }
                }
            }
            Act::CopyPath => self.copy_path(),
            Act::NewFolder => self.new_folder(),
            Act::SelectAll => {
                let f = self.st.folder_mut();
                let keys = std::mem::take(&mut f.keys);
                f.sel.select_all(&keys);
                f.keys = keys;
                self.selection_changed();
            }
            Act::Refresh => {
                self.places();
                self.refresh();
            }
            Act::Undo => self.undo_last(),
            Act::CloseToast => {
                self.st.toast = None;
                self.dirty |= screen::FLOAT;
            }
            Act::JobPause(id) => {
                if let Some(j) = self.st.jobs.iter_mut().find(|j| j.id == id) {
                    j.paused = !j.paused;
                    if j.paused {
                        j.control.pause();
                    } else {
                        j.control.resume();
                    }
                    self.dirty |= screen::FLOAT;
                }
            }
            Act::JobCancel(id) => {
                if let Some(j) = self.st.jobs.iter().find(|j| j.id == id) {
                    j.control.cancel();
                    j.cancel.store(true, Relaxed);
                }
            }
        }
    }

    pub(super) fn selection_changed(&mut self) {
        self.dirty |= screen::LIST | screen::DETAILS | screen::FLOAT;
    }

    pub(super) fn select_row(&mut self, row: usize) {
        let f = self.st.folder_mut();
        if let Some(key) = f.keys.get(row).cloned() {
            f.sel.only(&key);
            self.reveal(row);
            self.selection_changed();
        }
    }

    fn set_view(&mut self, view: View) {
        self.st.tabs.active_mut().view = view;
        self.st.tabs.active_mut().scroll = 0.0;
        self.st.config.view = view;
        self.st.config.save();
        self.st.rename = None;
        self.reflow = true;
        self.dirty = screen::ALL;
    }

    fn set_order(&mut self, mut order: Order) {
        order.folders_first = order.key != Key::Modified;
        self.st.tabs.active_mut().order = order;
        self.rearrange(true);
        self.dirty |= screen::TOP_PANE;
    }

    fn sort_menu(&mut self) {
        self.open_menu(menus::sort(&self.st));
    }

    pub(super) fn open_menu(&mut self, menu: Menu) {
        self.st.field = None;
        self.st.menu = None;
        self.screen.menu_rect = Default::default();
        self.st.menu = Some(menu);
        let _ = self.screen.hover(None);
        self.dirty |= screen::MENU | screen::TOP_PANE;
    }

    pub(super) fn close_menu(&mut self) {
        if self.st.menu.take().is_some() {
            let _ = self.screen.hover(None);
            self.dirty |= screen::MENU;
        }
    }

    /// The menu of the selection, or of the folder when nothing is selected.
    pub(super) fn context_menu(&mut self, at: (f32, f32)) {
        let items = menus::context(&self.st, clip::can_paste());
        self.open_menu(Menu { items, at, width: 232.0, focus: None });
    }

    /// Windows' own menu at a point of the window.
    pub(super) fn windows_menu(&mut self, at: (f32, f32)) {
        self.close_menu();
        let k = self.screen.scale;
        let (x, y) = win::to_screen(self.window, (at.0 * k) as i32, (at.1 * k) as i32);
        let paths = self.st.selected_paths();
        // It is painted under the menu first: the menu has a loop of its own.
        self.flush();
        let picked = if paths.is_empty() {
            let Some(dir) = self.st.dir().map(str::to_string) else { return };
            menu::show_for_background(self.window, &dir, x, y)
        } else {
            menu::show_for_items(self.window, &paths, x, y)
        };
        match picked {
            Ok(menu::Picked::Rename) => self.start_rename(),
            Ok(menu::Picked::Ran) => self.refresh(),
            Ok(menu::Picked::Nothing) => {}
            Err(_) => self.say(w(self.st.lang()).failed, false),
        }
    }

    /// The selected folder, when exactly one thing is selected and it is one.
    fn one_folder(&self) -> Option<String> {
        match self.st.folder().selected()[..] {
            [row] => self.st.folder().entry(row).filter(|e| e.is_dir()).and_then(|_| self.st.path_of(row)),
            _ => None,
        }
    }

    pub(super) fn open(&mut self) {
        if let Some(dir) = self.one_folder() {
            return self.go(Place::Dir(dir));
        }
        let mut files = Vec::new();
        let mut folders = Vec::new();
        for row in self.st.folder().selected().into_iter().take(MOST_OPENED) {
            let (Some(e), Some(p)) = (self.st.folder().entry(row), self.st.path_of(row)) else { continue };
            if e.is_dir() {
                folders.push(p);
            } else {
                files.push(p);
            }
        }
        for p in folders {
            self.new_tab(Place::Dir(p), false);
        }
        if files.is_empty() {
            return;
        }
        // A file on a slow share must not hold up the window.
        let (post, window) = (self.post.clone(), self.window);
        let _ = worker("open", Com::Apartment, move || post.send(Msg::Opened(menu::open(window, &files))));
    }

    fn properties(&mut self) {
        let mut paths = self.st.selected_paths();
        if paths.is_empty() {
            paths.extend(self.st.dir().map(str::to_string));
        }
        if !paths.is_empty() && !menu::properties(self.window, &paths) {
            self.say(w(self.st.lang()).failed, false);
        }
    }

    fn copy_path(&mut self) {
        let mut paths = self.st.selected_paths();
        if paths.is_empty() {
            paths.extend(self.st.dir().map(str::to_string));
        }
        if !paths.is_empty() && clip::put_text(self.window, &paths.join("\r\n")) {
            self.say(w(self.st.lang()).path_copied, false);
        }
    }

    fn put_on_clipboard(&mut self, effect: Effect) {
        let paths = self.st.selected_paths();
        if paths.is_empty() || *self.st.place() == Place::Drives || !clip::put_files(self.window, &paths, effect) {
            return;
        }
        self.st.cut = if effect == Effect::Cut { paths.iter().map(|p| p.to_lowercase()).collect() } else { Default::default() };
        self.selection_changed();
    }

    /// The clipboard changed: what was cut stays dim only while it is still there.
    pub(super) fn clipboard_changed(&mut self) {
        if self.st.cut.is_empty() {
            return;
        }
        let still = clip::files(self.window).is_some_and(|(paths, effect)| effect == Effect::Cut && paths.iter().all(|p| self.st.cut.contains(&p.to_lowercase())));
        if !still {
            self.st.cut.clear();
            self.selection_changed();
        }
    }

    fn paste(&mut self) {
        let Some(dir) = self.st.dir().map(str::to_string) else { return };
        let Some((paths, effect)) = clip::files(self.window).filter(|f| !f.0.is_empty()) else {
            return self.say(w(self.st.lang()).nothing_to_paste, false);
        };
        self.transfer(paths, dir, effect == Effect::Cut, effect == Effect::Cut);
    }

    /// Copies or moves files into a folder.
    pub(super) fn transfer(&mut self, from: Vec<String>, to: String, moving: bool, pasting_cut: bool) -> Option<u64> {
        let home = |p: &String| path::parent(p).is_some_and(|d| path::same(&d, &to));
        if moving && from.iter().all(home) {
            return None;
        }
        let what = what_of(&from, self.st.lang(), &to);
        let (kind, work) = if moving { (JobKind::Move, Work::Move { from, to }) } else { (JobKind::Copy, Work::Copy { from, to }) };
        let id = self.job(kind, what, work)?;
        if pasting_cut {
            self.cut_jobs.insert(id);
        }
        Some(id)
    }

    pub(super) fn delete(&mut self, forever: bool) {
        let paths = self.st.selected_paths();
        if paths.is_empty() || *self.st.place() == Place::Drives {
            return;
        }
        let what = count_of(paths.len(), self.st.lang());
        if !forever {
            self.job(JobKind::Recycle, what, Work::Recycle(paths));
            return;
        }
        let id = self.number();
        let control = Control::default();
        let post = self.post.clone();
        let how = How { owner: self.window, silent: false };
        self.st.jobs.push(Job { id, kind: JobKind::Forever, what, done: 0, total: 0, paused: false, control: control.clone(), cancel: Arc::default() });
        if jobs::delete_forever(paths, how, control, move |event| post.send(Msg::Job { id, event })).is_err() {
            self.st.jobs.retain(|j| j.id != id);
            self.say(w(self.st.lang()).failed, false);
        }
        self.dirty |= screen::FLOAT;
    }

    fn job(&mut self, kind: JobKind, what: String, work: Work) -> Option<u64> {
        let id = self.number();
        let control = Control::default();
        let post = self.post.clone();
        let how = How { owner: self.window, silent: false };
        self.st.jobs.push(Job { id, kind, what, done: 0, total: 0, paused: false, control: control.clone(), cancel: Arc::default() });
        self.dirty |= screen::FLOAT;
        if jobs::start(work, how, control, move |event| post.send(Msg::Job { id, event })).is_err() {
            self.st.jobs.retain(|j| j.id != id);
            self.say(w(self.st.lang()).failed, false);
            return None;
        }
        Some(id)
    }

    pub(super) fn job_event(&mut self, id: u64, event: jobs::Event) {
        match event {
            jobs::Event::Progress { done, total } => {
                if let Some(j) = self.st.jobs.iter_mut().find(|j| j.id == id) {
                    (j.done, j.total) = (done, total);
                    if j.shown() {
                        self.dirty |= screen::FLOAT;
                    }
                }
            }
            jobs::Event::Failed(_) => {}
            jobs::Event::Finished(report) => {
                let Some(at) = self.st.jobs.iter().position(|j| j.id == id) else { return };
                let kind = self.st.jobs.remove(at).kind;
                let words = w(self.st.lang());
                let pasted = self.cut_jobs.remove(&id);
                if pasted && !report.aborted && report.failed.is_empty() {
                    clip::clear(self.window);
                    self.st.cut.clear();
                }
                let recycled = kind == JobKind::Recycle && report.done.is_some();
                if kind != JobKind::Undo {
                    if let Some(done) = report.done {
                        self.undo.push(done);
                    }
                }
                if let Some(f) = report.failed.first() {
                    let why = match f.why {
                        Why::Exists => words.exists,
                        Why::Changed => words.changed,
                        Why::Missing => words.missing,
                        Why::NoRecycle => words.no_recycle,
                        Why::BadName => words.bad_name,
                        Why::Windows(_) => words.failed,
                    };
                    let name = path::name(&f.path).to_string();
                    self.say(&format!("{name}: {why}"), recycled);
                } else if recycled {
                    self.say(words.recycled, true);
                }
                if kind == JobKind::NewFolder {
                    if let Some(made) = report.made.first() {
                        self.st.folder_mut().wanted = Some((path::name(made).to_string(), true));
                    }
                }
                self.after_job();
            }
        }
        self.dirty |= screen::FLOAT;
    }

    /// The folder is brought up to date without waiting for the watcher, which a network folder may not have.
    fn after_job(&mut self) {
        if self.st.folder().search.is_some() {
            self.search_deeper();
        } else {
            self.refresh();
        }
    }

    fn undo_last(&mut self) {
        match self.undo.pop() {
            Some(done) => {
                if self.st.toast.take().is_some() {
                    self.dirty |= screen::FLOAT;
                }
                self.job(JobKind::Undo, String::new(), Work::Undo(done));
            }
            None => self.say(w(self.st.lang()).nothing_to_undo, false),
        }
    }

    fn new_folder(&mut self) {
        let Some(dir) = self.st.dir().map(str::to_string) else { return };
        let f = self.st.folder();
        if f.search.is_some() || f.error.is_some() {
            return;
        }
        let taken: std::collections::HashSet<String> = f.entries.iter().map(|e| e.name.to_lowercase()).collect();
        let Some(name) = names::free_name(w(self.st.lang()).new_folder, true, |n| taken.contains(&n.to_lowercase())) else { return };
        // The new folder must not be filtered away.
        self.clear_search();
        self.job(JobKind::NewFolder, String::new(), Work::NewFolder { parent: dir, name });
    }

    pub(super) fn start_rename(&mut self) {
        self.close_menu();
        if *self.st.place() == Place::Drives {
            return;
        }
        let f = self.st.folder();
        let Some(row) = f.sel.focused_row(&f.keys).filter(|&r| f.sel.is_selected(&f.keys[r])).or_else(|| f.selected().first().copied()) else { return };
        let (Some(e), Some(full), Some(key)) = (f.entry(row), self.st.path_of(row), f.keys.get(row).cloned()) else { return };
        let mut field = TextBox::new(&e.name);
        field.anchor = 0;
        field.caret = names::stem_len(&e.name, e.is_dir());
        self.st.rename = Some(Rename { key, path: full, field, error: None });
        self.st.field = Some(Field::Rename);
        self.reveal(row);
        self.selection_changed();
    }

    /// Takes the typed name. False when it cannot be used: the field stays open and says why.
    pub(super) fn commit_rename(&mut self) -> bool {
        let Some(r) = &self.st.rename else { return true };
        let (old, new) = (path::name(&r.path).to_string(), r.field.text.clone());
        let mut why = None;
        if new != old {
            if let Err(e) = names::check(&new) {
                why = Some(invalid(self.st.lang(), e));
            } else if new.to_lowercase() != old.to_lowercase() && self.st.folder().search.is_none() && self.st.folder().entries.iter().any(|e| e.name.to_lowercase() == new.to_lowercase()) {
                why = Some(w(self.st.lang()).exists.to_string());
            }
        }
        if let Some(why) = why {
            if let Some(r) = &mut self.st.rename {
                r.error = Some(why);
            }
            self.dirty |= screen::LIST;
            return false;
        }
        let Some(r) = self.st.rename.take() else { return true };
        self.st.field = None;
        self.dirty |= screen::LIST;
        if new != old {
            if self.st.folder().search.is_none() {
                self.st.folder_mut().wanted = Some((new.clone(), false));
            }
            self.job(JobKind::Rename, String::new(), Work::Rename { item: r.path, name: new });
        }
        true
    }

    /// Before the view moves on: the name being typed is taken, or the move does not happen.
    pub(super) fn settle_rename(&mut self) -> bool {
        self.st.rename.is_none() || self.commit_rename()
    }

    pub(super) fn cancel_rename(&mut self) {
        if self.st.rename.take().is_some() {
            self.st.field = None;
            self.dirty |= screen::LIST;
        }
    }

    pub(super) fn edit_path(&mut self) {
        if !self.settle_rename() {
            return;
        }
        if self.st.field != Some(Field::Path) {
            let text = self.st.dir().map_or_else(String::new, str::to_string);
            self.st.path = TextBox::new(&text);
            self.st.path.select_all();
            self.st.field = Some(Field::Path);
            self.dirty |= screen::TOP_PANE;
        }
    }

    pub(super) fn commit_path(&mut self) {
        let typed = self.st.path.text.clone();
        self.st.field = None;
        self.dirty |= screen::TOP_PANE;
        if typed.trim().is_empty() {
            return;
        }
        match path::normalize(&typed, self.st.place(), |v| std::env::var(v).ok()) {
            Some(place) => self.go(place),
            None => self.say(w(self.st.lang()).bad_path, false),
        }
    }

    fn zip_job(&mut self, kind: JobKind, what: String, name: &str, run: impl FnOnce(&AtomicBool) -> Result<String, ZipError> + Send + 'static) {
        let id = self.number();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let post = self.post.clone();
        self.st.jobs.push(Job { id, kind, what, done: 0, total: 0, paused: false, control: Control::default(), cancel });
        if worker(name, Com::Shared, move || post.send(Msg::Packed { id, result: run(&stop) })).is_err() {
            self.st.jobs.retain(|j| j.id != id);
            self.say(w(self.st.lang()).failed, false);
        }
        self.dirty |= screen::FLOAT;
    }

    fn compress(&mut self) {
        let paths = self.st.selected_paths();
        let Some(dir) = paths.first().and_then(|p| path::parent(p)) else { return };
        let stem = match &paths[..] {
            [one] => std::path::Path::new(one).file_stem().map(|s| s.to_string_lossy().into_owned()),
            _ => Some(path::name(&dir).trim_end_matches(':').to_string()),
        };
        let to = path::join(&dir, &format!("{}.zip", stem.filter(|s| !s.is_empty()).unwrap_or_else(|| "Archive".into())));
        let what = count_of(paths.len(), self.st.lang());
        self.zip_job(JobKind::Zip, what, "zip", move |cancel| zip::compress(&paths, &to, cancel));
    }

    fn extract(&mut self) {
        let [archive] = &self.st.selected_paths()[..] else { return };
        let Some(dir) = path::parent(archive) else { return };
        let (archive, what) = (archive.clone(), path::name(archive).to_string());
        self.zip_job(JobKind::Unzip, what, "unzip", move |cancel| zip::extract(&archive, &dir, cancel));
    }

    pub(super) fn packed(&mut self, id: u64, result: Result<String, ZipError>) {
        let Some(at) = self.st.jobs.iter().position(|j| j.id == id) else { return };
        let kind = self.st.jobs.remove(at).kind;
        let words = w(self.st.lang());
        match result {
            Ok(made) => {
                if self.st.folder().search.is_none() {
                    self.st.folder_mut().wanted = Some((path::name(&made).to_string(), false));
                }
                self.say(if kind == JobKind::Zip { words.zipped } else { words.unzipped }, false);
            }
            Err(ZipError::Cancelled) => {}
            Err(ZipError::Unsafe(_)) => self.say(words.zip_unsafe, false),
            Err(_) => self.say(words.zip_failed, false),
        }
        self.dirty |= screen::FLOAT;
        self.after_job();
    }
}

fn count_of(n: usize, lang: files_core::text::Lang) -> String {
    files_core::text::count(n, lang, crate::look::decimal(lang))
}

/// "128 mục sang D:", for the pill.
fn what_of(from: &[String], lang: files_core::text::Lang, to: &str) -> String {
    let word = if lang == files_core::text::Lang::Vi { "sang" } else { "to" };
    let place = path::name(to);
    format!("{} {word} {place}", count_of(from.len(), lang))
}
