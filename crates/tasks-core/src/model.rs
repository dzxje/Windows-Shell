//! What the parts of the task manager tell each other.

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
    /// The code of the error.
    Other(i32),
}
