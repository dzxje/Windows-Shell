//! The desktop: a window behind all others on every screen, with the wallpaper and the icons of the desktop folder. For when
//! Windows Shell is the shell and Explorer does not run.
//!
//! It is painted with GDI, and the picture lies in a file that is mapped into memory: Windows can take those pages away at any
//! time, so they cost next to nothing. What icons do, their menus, opening, dropping and renaming, is done by the shell folder
//! of Windows, which works in any process.
pub mod grid;
pub mod picture;

#[cfg(windows)]
mod drop;
#[cfg(windows)]
mod items;
#[cfg(windows)]
mod view;
#[cfg(windows)]
mod wall;

#[cfg(windows)]
pub use view::{close, here, run, there};
