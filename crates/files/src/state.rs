//! What the window shows, as plain data. The views read it and nothing else, so they work without a window or a disk.
use crate::look::{Config, Look};
use crate::os::icons::Want;
use crate::os::jobs::Control;
use crate::os::places::{Drive, Place as Known};
use crate::os::read::ReadError;
use files_core::entry::{Entry, Flags};
use files_core::fold::{fold, Query};
use files_core::group::{groups, Group};
use files_core::layout::{Flow, Panes, DRIVE_ROW, ROW};
use files_core::path::{self, Place};
use files_core::select::Selection;
use files_core::sort::{sort, Key, Order};
use files_core::tabs::{Tabs, View};
use files_core::text::Lang;
use smooth_compose::Bitmap;
use smooth_core::edit::TextBox;
use smooth_shapes::color::Palette;
use smooth_shapes::Rect;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use window::lights::Light;

/// What a click or a key asks for.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Act {
    /// Only takes the click, so that nothing below gets it.
    #[default]
    None,
    TabSelect(usize),
    TabClose(usize),
    NewTab,
    Minimise,
    Maximise,
    CloseWindow,
    Back,
    Forward,
    Up,
    Go(Place),
    EditPath,
    PathField,
    SearchField,
    ClearSearch,
    View(View),
    SortMenu,
    SortBy(Key),
    SortDown(bool),
    ToggleDetails,
    ToggleHidden,
    RecycleBin,
    /// A row, by its position in the view. For screen readers; the mouse finds rows by the layout.
    Row(usize),
    Open,
    OpenTab,
    OpenWith,
    Cut,
    Copy,
    Paste,
    Rename,
    Zip,
    Unzip,
    Delete,
    Properties,
    WindowsMenu,
    Terminal,
    CopyPath,
    NewFolder,
    SelectAll,
    Refresh,
    Undo,
    CloseToast,
    JobPause(u64),
    JobCancel(u64),
    RenameField,
}

impl Act {
    /// The round button of the window this is, if it is one.
    pub fn light(&self) -> Option<Light> {
        match self {
            Act::CloseWindow => Some(Light::Close),
            Act::Minimise => Some(Light::Minimise),
            Act::Maximise => Some(Light::Zoom),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    /// A tab or a choice, and whether it is the chosen one.
    Choice(bool),
    /// A row of the folder, and whether it is selected.
    Item(bool),
    Field,
}

/// A clickable place a view declared while painting.
#[derive(Clone, Debug)]
pub struct Spot {
    pub r: Rect,
    pub act: Act,
    pub label: String,
    pub role: Role,
    /// Corner radius of the hover highlight; none: no highlight.
    pub glow: Option<f32>,
}

/// A recursive search, apart from the folder's own entries.
pub struct Search {
    pub req: u64,
    pub running: bool,
    /// Stopped at the most results that are kept.
    pub full: bool,
    pub cancel: Arc<AtomicBool>,
}

/// What a tab holds of its place.
#[derive(Default)]
pub struct Folder {
    pub entries: Vec<Entry>,
    /// The folder of each entry, for search results only; otherwise empty.
    pub from: Vec<String>,
    folded: Vec<String>,
    /// All entries in order; computed when the entries or the order change.
    sorted: Vec<usize>,
    /// What shows, in order, as positions in `entries`.
    pub rows: Vec<usize>,
    /// What the selection knows each row by.
    pub keys: Vec<String>,
    pub groups: Vec<Group>,
    pub sel: Selection,
    /// The number of the read that is wanted.
    pub read: u64,
    pub cancel: Arc<AtomicBool>,
    pub loading: bool,
    /// A read that replaces the entries when it is complete.
    pub incoming: Option<Vec<Entry>>,
    pub error: Option<ReadError>,
    pub query: TextBox,
    pub search: Option<Search>,
    /// A name or path to select once it is there, and whether to rename it then.
    pub wanted: Option<(String, bool)>,
}

impl Folder {
    pub fn set_entries(&mut self, entries: Vec<Entry>) {
        self.entries.clear();
        self.from.clear();
        self.folded.clear();
        self.sorted.clear();
        self.add(entries);
    }
    pub fn add(&mut self, more: Vec<Entry>) {
        self.folded.extend(more.iter().map(|e| fold(&e.name)));
        self.entries.extend(more);
    }
    pub fn key(&self, entry: usize) -> String {
        match self.from.get(entry) {
            Some(dir) => path::join(dir, &self.entries[entry].name),
            None => self.entries[entry].name.clone(),
        }
    }
    pub fn entry(&self, row: usize) -> Option<&Entry> {
        self.entries.get(*self.rows.get(row)?)
    }
    /// Orders, filters and groups again. `resort` is false when only the filter changed.
    pub fn arrange(&mut self, order: Order, hidden: bool, drives: bool, now: i64, resort: bool) {
        if drives {
            self.sorted = (0..self.entries.len()).collect();
        } else if resort || self.sorted.len() != self.entries.len() {
            self.sorted = sort(&self.entries, order);
        }
        // Search results already match what was typed.
        let query = if self.search.is_some() { Query::default() } else { Query::new(&self.query.text) };
        self.rows = self
            .sorted
            .iter()
            .copied()
            .filter(|&i| {
                let e = &self.entries[i];
                (hidden || drives || !e.flags.hidden) && (query.is_empty() || query.matches_folded(&self.folded[i]))
            })
            .collect();
        self.keys = self.rows.iter().map(|&i| self.key(i)).collect();
        self.groups = if drives { Vec::new() } else { groups(&self.entries, &self.rows, order, now, crate::look::local) };
        // While a folder is still coming in, what was selected may not have arrived yet.
        if !self.loading {
            self.sel.retain(&self.keys);
        }
    }
    pub fn selected(&self) -> Vec<usize> {
        self.sel.selected_rows(&self.keys)
    }
}

/// What a context or sort menu offers.
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub glyph: Option<char>,
    pub label: String,
    pub hint: &'static str,
    pub act: Act,
    pub off: bool,
    /// A line above it.
    pub line: bool,
    /// The dot of a choice.
    pub chosen: Option<bool>,
}

pub struct Menu {
    pub items: Vec<Item>,
    /// Where it was asked for, in the window.
    pub at: (f32, f32),
    pub width: f32,
    /// The item the keyboard is on.
    pub focus: Option<usize>,
}

pub struct Rename {
    pub key: String,
    pub path: String,
    pub field: TextBox,
    /// Why the name cannot be used.
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Path,
    Search,
    Rename,
}

pub struct Toast {
    pub text: String,
    pub undo: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    Copy,
    Move,
    Recycle,
    Forever,
    Rename,
    NewFolder,
    Undo,
    Zip,
    Unzip,
}

pub struct Job {
    pub id: u64,
    pub kind: JobKind,
    /// What is being worked on, for the pill.
    pub what: String,
    pub done: u32,
    pub total: u32,
    pub paused: bool,
    pub control: Control,
    pub cancel: Arc<AtomicBool>,
}

impl Job {
    /// Whether the pill shows it.
    pub fn shown(&self) -> bool {
        matches!(self.kind, JobKind::Copy | JobKind::Move | JobKind::Forever | JobKind::Zip | JobKind::Unzip)
    }
}

#[derive(Default)]
pub struct Pictures {
    pub ready: HashMap<Want, Option<Rc<Bitmap>>>,
    /// Asked for while painting and not there yet.
    pub wanted: RefCell<Vec<Want>>,
}

pub struct State {
    pub tabs: Tabs,
    /// One for each tab, in the same order.
    pub folders: Vec<Folder>,
    pub drives: Vec<Drive>,
    pub known: Vec<(Known, String)>,
    pub config: Config,
    pub look: Look,
    pub pal: Palette,
    /// The window's size in DIPs.
    pub size: (f32, f32),
    pub maximised: bool,
    /// Another window is in front.
    pub inactive: bool,
    /// The pointer is over the window's buttons, and which of them is held down.
    pub lights_over: bool,
    pub light_down: Option<Light>,
    pub field: Option<Field>,
    pub path: TextBox,
    pub rename: Option<Rename>,
    /// Paths that were cut, in lower case.
    pub cut: HashSet<String>,
    pub toast: Option<Toast>,
    pub jobs: Vec<Job>,
    pub menu: Option<Menu>,
    /// Local time, set before each painting.
    pub now: i64,
    pub pictures: Pictures,
}

impl State {
    pub fn new(place: Place, config: Config, look: Look) -> State {
        let mut tabs = Tabs::new(place);
        tabs.active_mut().view = config.view;
        State {
            tabs,
            folders: vec![Folder::default()],
            drives: Vec::new(),
            known: Vec::new(),
            config,
            look,
            pal: Palette::new(look.dark, look.accent, 0.92),
            size: (1180.0, 720.0),
            maximised: false,
            inactive: false,
            lights_over: false,
            light_down: None,
            field: None,
            path: TextBox::default(),
            rename: None,
            cut: HashSet::new(),
            toast: None,
            jobs: Vec::new(),
            menu: None,
            now: 0,
            pictures: Pictures::default(),
        }
    }
    pub fn lang(&self) -> Lang {
        self.config.lang
    }
    pub fn folder(&self) -> &Folder {
        &self.folders[self.tabs.active_index()]
    }
    pub fn folder_mut(&mut self) -> &mut Folder {
        &mut self.folders[self.tabs.active_index()]
    }
    pub fn place(&self) -> &Place {
        self.tabs.active().place()
    }
    pub fn view(&self) -> View {
        // The drives are always a list.
        if *self.place() == Place::Drives {
            View::List
        } else {
            self.tabs.active().view
        }
    }
    /// The folder on the disk that is shown, if one is.
    pub fn dir(&self) -> Option<&str> {
        match self.place() {
            Place::Dir(p) => Some(p),
            _ => None,
        }
    }
    pub fn panes(&self) -> Panes {
        files_core::layout::panes(self.size.0, self.size.1, self.config.details)
    }
    /// Orders the active folder again.
    pub fn arrange(&mut self, resort: bool) {
        let (at, order, hidden, now) = (self.tabs.active_index(), self.tabs.active().order, self.config.hidden, self.now);
        let drives = *self.tabs.active().place() == Place::Drives;
        let f = &mut self.folders[at];
        if drives {
            let entries = self.drives.iter().map(|d| Entry { name: d.root.clone(), flags: Flags { dir: true, ..Flags::default() }, size: d.total.unwrap_or(0), modified: 0, created: 0 }).collect();
            f.set_entries(entries);
        }
        f.arrange(order, hidden, drives, now, resort);
    }
    /// The height of the column header above the rows.
    pub fn head(&self) -> f32 {
        if self.view() == View::List && *self.place() != Place::Drives {
            35.0
        } else {
            4.0
        }
    }
    /// The part of the card the rows scroll in, from the card's own corner.
    pub fn body(&self) -> Rect {
        let c = self.panes().card;
        let head = self.head();
        smooth_shapes::rect(0.0, head, c.w, (c.h - head).max(0.0))
    }
    pub fn flow(&self) -> Flow {
        let f = self.folder();
        let width = self.panes().card.w;
        let runs: Vec<_> = f.groups.iter().map(|g| g.rows.clone()).collect();
        match self.view() {
            View::Grid => Flow::grid(f.rows.len(), &runs, width),
            View::List => Flow::list(f.rows.len(), &runs, width, if *self.place() == Place::Drives { DRIVE_ROW } else { ROW }),
        }
    }
    /// The full path of a row.
    pub fn path_of(&self, row: usize) -> Option<String> {
        let f = self.folder();
        let &i = f.rows.get(row)?;
        let name = &f.entries.get(i)?.name;
        match (f.from.get(i), self.place()) {
            (Some(dir), _) | (None, Place::Dir(dir)) => Some(path::join(dir, name)),
            (None, Place::Drives) => Some(name.clone()),
            (None, Place::Bin) => None,
        }
    }
    pub fn selected_paths(&self) -> Vec<String> {
        self.folder().selected().into_iter().filter_map(|r| self.path_of(r)).collect()
    }
    /// The name a place has on a tab.
    pub fn title(&self, place: &Place) -> String {
        if let Place::Dir(p) = place {
            if let Some((k, _)) = self.known.iter().find(|(_, dir)| path::same(dir, p)) {
                if let Some(n) = self.known_name(*k) {
                    return n;
                }
            }
        }
        place.label(self.lang())
    }
    pub fn known_name(&self, k: Known) -> Option<String> {
        let w = crate::words::w(self.lang());
        Some(match k {
            Known::Desktop => w.desktop.into(),
            Known::Downloads => w.downloads.into(),
            Known::Documents => w.documents.into(),
            Known::Pictures => w.pictures.into(),
            Known::Music => w.music.into(),
            Known::Videos => w.videos.into(),
            Known::OneDrive => "OneDrive".into(),
            Known::Profile => return None,
        })
    }
    /// The way to a place. Inside the user's own folder it starts there, with the known folders by their names.
    pub fn crumbs(&self, place: &Place) -> Vec<(String, Place)> {
        let all = place.crumbs(self.lang());
        let profile = self.known.iter().find(|(k, _)| *k == Known::Profile).map(|(_, p)| p.as_str());
        let start = profile.and_then(|p| all.iter().position(|c| matches!(&c.place, Place::Dir(d) if path::same(d, p)))).unwrap_or(0);
        all.into_iter().skip(start).map(|c| (self.title(&c.place), c.place)).collect()
    }
    pub fn drive_name(&self, d: &Drive) -> String {
        use crate::os::places::DriveKind;
        let w = crate::words::w(self.lang());
        let label = if !d.label.is_empty() {
            &d.label
        } else {
            match d.kind {
                DriveKind::Removable => w.removable,
                DriveKind::Network => w.network,
                DriveKind::Cd => w.cd,
                _ => w.disk,
            }
        };
        format!("{label} ({})", d.root.trim_end_matches('\\'))
    }
    /// A picture if it has arrived; otherwise it is asked for after this painting.
    pub fn picture(&self, want: Want) -> Option<Rc<Bitmap>> {
        match self.pictures.ready.get(&want) {
            Some(p) => p.clone(),
            None => {
                self.pictures.wanted.borrow_mut().push(want);
                None
            }
        }
    }
    /// The job the pill shows, and how many more there are.
    pub fn job(&self) -> Option<(&Job, usize)> {
        let mut shown = self.jobs.iter().filter(|j| j.shown());
        let first = shown.next()?;
        Some((first, shown.count()))
    }
}
