//! What the window shows. Views read it, only the program changes it.
use crate::look::Look;
use smooth_compose::Bitmap;
use std::collections::HashMap;
use std::rc::Rc;
use tasks_core::history::Ring;
use tasks_core::list::{self, Role, Row, View};
use tasks_core::model::*;
use tasks_core::text::Lang;

/// Seconds a chart goes back.
pub const PAST: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Processes,
    Performance,
    Startup,
}

/// What the performance page shows large.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Metric {
    #[default]
    Cpu,
    Memory,
    Disk(u32),
    Net(String),
}

/// A row that stays the same when the list is made anew.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowKey {
    Group(String),
    Process(Id),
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

/// A question that has to be answered first.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub title: String,
    pub ids: Vec<Id>,
    /// Windows stops when this ends.
    pub critical: bool,
    /// Belongs to Windows; otherwise it is asked because there are several.
    pub system: bool,
}

/// The past of every chart: percent, or bytes per second.
pub struct Charts {
    pub cpu: Ring,
    pub memory: Ring,
    /// Active time, read and written.
    pub disks: HashMap<u32, [Ring; 3]>,
    /// Received and sent.
    pub nets: HashMap<String, [Ring; 2]>,
}

impl Default for Charts {
    fn default() -> Self {
        Self { cpu: Ring::new(PAST), memory: Ring::new(PAST), disks: HashMap::new(), nets: HashMap::new() }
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
        self.rows = list::rows(&self.procs, &self.view);
    }
    pub fn row(&self) -> Option<&Row> {
        let k = self.chosen.as_ref()?;
        self.rows.iter().find(|r| key(r).as_ref() == Some(k))
    }
}
