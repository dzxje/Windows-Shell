//! What `tasks.exe` and `settings.exe` share: a window with a frame of its own, the look of Windows, controls that are
//! painted and written down in the same pass, pictures without a window, and what screen readers see.

#[cfg(windows)]
pub mod canvas;
#[cfg(windows)]
pub mod chrome;
/// Its geometry needs no screen, so it is tested everywhere.
pub mod lights;
#[cfg(windows)]
pub mod look;
#[cfg(windows)]
pub mod render;
#[cfg(windows)]
pub mod ui;
#[cfg(windows)]
pub mod uia;
#[cfg(windows)]
pub mod win;
