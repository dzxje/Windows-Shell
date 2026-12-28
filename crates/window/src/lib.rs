//! What `tasks.exe` and `settings.exe` share: a window with a frame of its own, the look of Windows, controls that are
//! painted and written down in the same pass, pictures without a window, and what screen readers see.
#![cfg(windows)]

pub mod canvas;
pub mod chrome;
pub mod look;
pub mod render;
pub mod ui;
pub mod uia;
pub mod win;
