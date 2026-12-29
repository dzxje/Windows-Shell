//! What the window shows. Views read it, only the program changes it.
use crate::lines::{self, Line};
use crate::look::Look;
use smooth_compose::Bitmap;
use std::collections::HashMap;
use std::rc::Rc;
use tasks_core::history::Ring;
use tasks_core::list::{self, Role, Row, View};
use tasks_core::model::*;
use tasks_core::past::Past;
use tasks_core::text::Lang;

/// Seconds a chart goes back.
pub const PAST: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Page {
    #[default]
    Processes,
    Performance,
    /// What was used since the window was opened.
    Past,
    Startup,
    Users,
    Details,
    Services,
}

impl Page {
    /// As they stand in the sidebar.
    pub const ALL: [Page; 7] = [Page::Processes, Page::Performance, Page::Past, Page::Startup, Page::Users, Page::Details, Page::Services];
    pub fn searches(self) -> bool {
        matches!(self, Page::Processes | Page::Past | Page::Details | Page::Services)
    }
}

/// What the performance page shows large.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Metric {
    #[default]
    Cpu,
    Memory,
    Disk(u32),
    Net(String),
    /// By the number Windows has for it.
    Gpu(u64),
}

/// A row that stays the same when the list is made anew.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RowKey {
    Group(String),
    Process(Id),
    App(String),
    Session(u32),
    Service(String),
}

pub fn key(row: &Row) -> Option<RowKey> {
    match &row.role {
        Role::Section(_) => None,
        Role::Group { key, .. } => Some(RowKey::Group(key.clone())),
        Role::Process => row.ids.first().map(|i| RowKey::Process(*i)),
    }
}

/// Everything a click or a key can mean.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Page(Page),
    Sort(list::Sort),
    Row(RowKey),
    /// Open or close a group.
    Toggle(String),
    /// One flat list instead of groups.
    Flat,
    Search,
    ClearSearch,
    End,
    EndTree,
    PriorityMenu,
    Priority(Priority),
    Service(Verb),
    /// Sort the table by the column with this place.
    Order(usize),
    /// Show the chosen process among the details.
    ToDetails,
    CloseMenu,
    RunOpen,
    RunField,
    RunAdmin,
    RunGo,
    Efficiency,
    Reveal,
    Metric(Metric),
    /// Switch the startup entry with this place in the list.
    Startup(usize),
    Language,
    Elevate,
    Confirm,
    Cancel,
    /// A place that takes the click and does nothing.
    Stay,
    Minimize,
    Maximize,
    Close,
}

/// What is done when a question was answered with yes.
#[derive(Clone, Debug, PartialEq)]
pub enum Todo {
    End,
    /// The children come first.
    Tree,
    Priority(Priority),
    /// Its name, and the process it ran as when it was asked.
    Service(Verb, String, u32),
}

/// A question that has to be answered first.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub todo: Todo,
    pub title: String,
    pub ids: Vec<Id>,
    /// Windows stops when this ends.
    pub critical: bool,
    /// Belongs to Windows; otherwise it is asked because there are several.
    pub system: bool,
}

/// The program or the one process that is chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub title: String,
    pub path: String,
    pub ids: Vec<Id>,
    /// A process and not a group.
    pub single: bool,
    pub efficient: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub label: String,
    pub act: Act,
    pub able: bool,
    pub ticked: bool,
}

impl Item {
    pub fn new(label: &str, act: Act, able: bool) -> Item {
        Item { label: label.into(), act, able, ticked: false }
    }
}

/// The menu of a row.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub at: (f32, f32),
    pub items: Vec<Item>,
}

/// What is typed to be started.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunBox {
    pub text: String,
    pub admin: bool,
}

/// The past of every chart: percent, or bytes per second.
pub struct Charts {
    pub cpu: Ring,
    pub memory: Ring,
    /// Active time, read and written.
    pub disks: HashMap<u32, [Ring; 3]>,
    /// Received and sent.
    pub nets: HashMap<String, [Ring; 2]>,
    pub gpus: HashMap<u64, Ring>,
}

impl Default for Charts {
    fn default() -> Self {
        Self { cpu: Ring::new(PAST), memory: Ring::new(PAST), disks: HashMap::new(), nets: HashMap::new(), gpus: HashMap::new() }
    }
}

impl Charts {
    pub fn take(&mut self, r: &Reading) {
        self.cpu.push(r.cpu);
        self.memory.push(if r.memory_total > 0 { r.memory_used as f32 / r.memory_total as f32 * 100.0 } else { 0.0 });
        self.disks.retain(|i, _| r.disks.iter().any(|d| d.index == *i));
        self.nets.retain(|n, _| r.nets.iter().any(|x| x.name == *n));
        for d in &r.disks {
            let c = self.disks.entry(d.index).or_insert_with(|| std::array::from_fn(|_| Ring::new(PAST)));
            c[0].push(d.active);
            c[1].push(d.read as f32);
            c[2].push(d.write as f32);
        }
        for n in &r.nets {
            let c = self.nets.entry(n.name.clone()).or_insert_with(|| std::array::from_fn(|_| Ring::new(PAST)));
            c[0].push(n.down as f32);
            c[1].push(n.up as f32);
        }
        // Not read while no page shows them, and then their past is not that of the last minute.
        self.gpus.retain(|l, _| r.gpus.iter().any(|g| g.luid == *l));
        for g in &r.gpus {
            self.gpus.entry(g.luid).or_insert_with(|| Ring::new(PAST)).push(g.busy);
        }
    }
}

#[derive(Default)]
pub struct State {
    pub page: Page,
    pub lang: Lang,
    pub look: Look,
    pub procs: Vec<Proc>,
    pub rows: Vec<Row>,
    pub view: View,
    pub chosen: Option<RowKey>,
    /// The search field has the keyboard.
    pub typing: bool,
    pub scroll: f32,
    pub reading: Reading,
    pub charts: Charts,
    pub metric: Metric,
    /// `None` until it was read.
    pub startup: Option<Vec<Startup>>,
    pub sessions: Vec<Session>,
    pub services: Option<Vec<Service>>,
    /// What services say about themselves, as far as it was read.
    pub about: HashMap<String, Option<String>>,
    pub past: Past,
    /// By which column the table of a page is sorted, and whether the other way round.
    pub orders: HashMap<Page, (usize, bool)>,
    /// The table of the page that is open.
    pub lines: Vec<Line>,
    pub menu: Option<Menu>,
    pub run: Option<RunBox>,
    /// By path. `None` is a file without an icon.
    pub icons: HashMap<String, Option<Rc<Bitmap>>>,
    pub hover: Option<Act>,
    pub down: Option<Act>,
    /// Shown only when the keyboard put it there.
    pub focus: Option<Act>,
    pub ask: Option<Ask>,
    /// A short message at the bottom.
    pub note: Option<String>,
    pub elevated: bool,
    pub maximized: bool,
    /// Another window is in front.
    pub inactive: bool,
}

impl State {
    pub fn t<'a>(&self, vi: &'a str, en: &'a str) -> &'a str {
        match self.lang {
            Lang::Vi => vi,
            Lang::En => en,
        }
    }
    pub fn sort_rows(&mut self) {
        if self.page == Page::Processes {
            self.rows = list::rows(&self.procs, &self.view);
        }
        self.lines = lines::make(self);
    }
    /// The column a table is sorted by: the one people look for first until another one is chosen.
    pub fn sorted(&self, page: Page) -> (usize, bool) {
        self.orders.get(&page).copied().unwrap_or((usize::from(page == Page::Past), false))
    }
    pub fn row(&self) -> Option<&Row> {
        let k = self.chosen.as_ref()?;
        self.rows.iter().find(|r| key(r).as_ref() == Some(k))
    }
    pub fn target(&self) -> Option<Target> {
        match (self.page, self.chosen.as_ref()?) {
            (Page::Processes, RowKey::Group(_)) => self.row().map(|r| Target { title: r.title.clone(), path: r.path.clone(), ids: r.ids.clone(), single: false, efficient: r.efficient }),
            (Page::Processes | Page::Details, RowKey::Process(id)) => {
                self.procs.iter().find(|p| p.id == *id).map(|p| Target { title: p.title.clone(), path: p.path.clone(), ids: vec![*id], single: true, efficient: p.efficient })
            }
            _ => None,
        }
    }
    pub fn service(&self) -> Option<&Service> {
        let Some(RowKey::Service(name)) = &self.chosen else { return None };
        self.services.iter().flatten().find(|s| s.name == *name)
    }
}
