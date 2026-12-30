//! What the parts of the task manager tell each other.
use std::sync::Arc;

/// A process. Windows uses numbers again, so the time it started belongs to its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id {
    pub pid: u32,
    /// Creation time, in 100 ns since 1601.
    pub start: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// Has a window that can be seen.
    App,
    #[default]
    Background,
    /// Belongs to Windows.
    Windows,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proc {
    pub id: Id,
    pub parent: u32,
    /// File name, such as `notepad.exe`.
    pub name: String,
    /// What the file says about itself, or the file name without its ending.
    pub title: String,
    /// Empty if Windows does not tell.
    pub path: String,
    pub kind: Kind,
    /// Share of the whole processor, 0..=100.
    pub cpu: f32,
    /// Private working set, in bytes.
    pub memory: u64,
    /// Read and written, in bytes per second.
    pub disk: u64,
    /// Windows stops when this one ends.
    pub critical: bool,
    /// Efficiency mode is on.
    pub efficient: bool,
    /// The busiest part of a graphics card, 0..=100, and the memory taken on it.
    pub gpu: f32,
    pub gpu_memory: u64,
    pub threads: u32,
    pub session: u32,
    /// All its threads were put to sleep, as Windows does with apps from the Store.
    pub suspended: bool,
    /// Its window does not answer.
    pub hung: bool,
    pub priority: Priority,
    /// Processor time since it started, in 100 ns, and all it has read and written.
    pub time: u64,
    pub io: u64,
    /// Only while the page with the details is open. `None` if Windows does not tell without administrator rights.
    pub user: Option<Arc<str>>,
    pub command: Option<Arc<str>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Idle,
    Below,
    #[default]
    Normal,
    Above,
    High,
    Realtime,
}

impl Priority {
    pub const ALL: [Priority; 6] = [Priority::Realtime, Priority::High, Priority::Above, Priority::Normal, Priority::Below, Priority::Idle];
    /// From the base priority of its threads.
    pub fn of_base(base: i32) -> Priority {
        match base {
            ..=4 => Priority::Idle,
            5..=6 => Priority::Below,
            7..=8 => Priority::Normal,
            9..=10 => Priority::Above,
            11..=15 => Priority::High,
            _ => Priority::Realtime,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Disk {
    pub index: u32,
    /// Bytes per second.
    pub read: u64,
    pub write: u64,
    /// 0..=100.
    pub active: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub name: String,
    /// Bytes per second.
    pub down: u64,
    pub up: u64,
}

/// A graphics card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gpu {
    /// What Windows calls it as long as it runs.
    pub luid: u64,
    pub name: String,
    /// Its busiest part, 0..=100.
    pub busy: f32,
    /// The parts by what they do, the busiest first.
    pub engines: Vec<(String, f32)>,
    /// Memory in use and there is, in bytes: its own, and what it may take of the computer's.
    pub dedicated: (u64, u64),
    pub shared: (u64, u64),
}

/// Somebody who is signed in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub id: u32,
    pub user: String,
    /// Signed in, but at the moment without a screen.
    pub away: bool,
    /// The one this program runs in.
    pub mine: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Run {
    Running,
    Starting,
    Stopping,
    Paused,
    #[default]
    Stopped,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Service {
    pub name: String,
    pub title: String,
    pub state: Run,
    /// 0 when it does not run.
    pub pid: u32,
    /// Windows accepts that it is stopped.
    pub can_stop: bool,
}

/// What to do with a service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Start,
    Stop,
    Restart,
}

/// The whole computer at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    /// 0..=100.
    pub cpu: f32,
    pub cores: Vec<f32>,
    pub cpu_name: String,
    pub memory_used: u64,
    pub memory_total: u64,
    pub committed: u64,
    pub commit_limit: u64,
    pub cached: u64,
    pub processes: u32,
    pub threads: u32,
    pub handles: u32,
    /// Seconds since Windows started.
    pub uptime: u64,
    pub disks: Vec<Disk>,
    pub nets: Vec<Net>,
    /// Empty while no page shows them.
    pub gpus: Vec<Gpu>,
}

/// Where Windows keeps something that starts with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
    UserRun,
    /// The same in HKLM, 64-bit view.
    MachineRun,
    /// The same in HKLM, 32-bit view.
    MachineRun32,
    UserFolder,
    CommonFolder,
}

impl Source {
    /// Changing it takes administrator rights.
    pub fn needs_admin(self) -> bool {
        !matches!(self, Source::UserRun | Source::UserFolder)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Startup {
    pub source: Source,
    /// Name of the registry value, or the file name in the folder with its ending.
    pub key: String,
    pub title: String,
    pub publisher: String,
    /// The program, if it could be found; otherwise empty.
    pub path: String,
    pub enabled: bool,
}

/// Why something could not be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    /// Administrator rights are missing.
    Denied,
    /// It ended in the meantime.
    Gone,
    /// Other services that run need it.
    Needed,
    /// There is no such file or service.
    Missing,
    /// The code of the error.
    Other(i32),
}
