//! Smooth Files: a light file manager in the look of the bar.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
#[cfg_attr(not(test), allow(dead_code))]
mod demo;
mod dnd;
mod look;
mod menus;
mod os;
mod png;
mod render;
mod screen;
mod state;
mod uia;
mod views;
mod win;
mod words;

use files_core::path::{normalize, Place};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

const HELP: &str = "files [folder]\nfiles --render <view> out.png [light] [vi|en] [scale=2]\nfiles --version\nfiles --help";

/// The folder named on the command line, taken from where the command was given.
fn start(arg: Option<&String>) -> Place {
    let Some(arg) = arg else { return app::home() };
    // A shortcut may hand over `"C:\"`, which arrives as `C:"`.
    let here = std::env::current_dir().map_or(Place::Drives, |d| Place::Dir(d.to_string_lossy().into_owned()));
    normalize(arg.trim_end_matches('"'), &here, |v| std::env::var(v).ok()).unwrap_or_else(app::home)
}

fn main() {
    look::crash_hook();
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    // A release build has no console of its own; the answers go to the one that ran it.
    let talk = || unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    };
    let result = match args.first().map(String::as_str) {
        Some("--version") => {
            talk();
            println!("Smooth Files {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("--help" | "/?") => {
            talk();
            println!("{HELP}");
            Ok(())
        }
        Some("--render") => {
            talk();
            render::run(&args[1..])
        }
        first => app::run(start(first.and(args.first()))),
    };
    if let Err(e) = result {
        talk();
        eprintln!("files: {e}");
        look::save("crash.txt", &format!("{}\n{e}\n", env!("CARGO_PKG_VERSION")));
        std::process::exit(1);
    }
}
