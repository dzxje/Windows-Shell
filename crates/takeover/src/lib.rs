//! Making Tệp the program that opens folders, drives and Win+E, for this user only, and undoing that.
//!
//! Everything is below `HKCU\Software\Classes`. What was there is written down before anything changes, and undoing puts exactly
//! that back. What is decided here needs no Windows and is tested everywhere; the registry is behind [`Registry`].

mod args;
mod plan;
#[cfg(windows)]
mod win;

pub use args::{parse, Open};
pub use plan::{disable, enable, leads_to, status, wanted, Error, Part, Registry, Report, Status, Value, Wanted, REG_SZ};
#[cfg(windows)]
pub use win::{data_dir, explorer, journal_path, leads_here, make_default, state, undo_all, undo_default, win_e, WinRegistry};
