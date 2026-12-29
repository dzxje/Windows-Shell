//! Tệp: a light file manager in the look of the bar.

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

use files_core::path::{self, normalize, Place};
use std::path::Path;
use takeover::{Open, Part, Status};

const HELP: &str = "files [folder]\nfiles /select,<path>\nfiles --make-default | --undo-default | --is-default\nfiles --render <view> out.png [light] [vi|en] [scale=2]\nfiles --version\nfiles --help";

/// A folder named on the command line, taken from where the command was given.
fn folder(arg: &str, dir: &Path) -> Place {
    let here = if dir.is_absolute() { Place::Dir(dir.to_string_lossy().into_owned()) } else { Place::Drives };
    normalize(arg, &here, |v| std::env::var(v).ok()).unwrap_or_else(app::home)
}

/// Whether that is for File Explorer, which then has it.
pub fn elsewhere(args: &[String]) -> bool {
    matches!(takeover::parse(args), Open::Explorer(line) if takeover::explorer(&line).is_ok())
}

/// Shows the window for what was asked in the folder `dir`, and returns when it is closed.
pub fn open(args: &[String], dir: &Path) -> windows::core::Result<()> {
    match takeover::parse(args) {
        Open::Usual => app::run(app::home(), None),
        Open::ThisPc => app::run(Place::Drives, None),
        Open::Folder(f) => app::run(folder(&f, dir), None),
        Open::Select(f) => match folder(&f, dir) {
            Place::Dir(p) => match path::parent(&p) {
                Some(up) => app::run(Place::Dir(up), Some(path::name(&p).to_string())),
                None => app::run(Place::Drives, None),
            },
            other => app::run(other, None),
        },
        Open::Explorer(line) => takeover::explorer(&line).map_err(Into::into),
    }
}

/// `--make-default`, `--undo-default`, `--is-default`: a line of text and the exit code.
fn default_folder_program(what: &str) -> i32 {
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let done: Result<i32, takeover::Error> = (|| match what {
        "--make-default" => {
            Part::ALL.into_iter().try_for_each(|p| takeover::make_default(p, &exe))?;
            println!("Folders now open with Files.");
            Ok(0)
        }
        "--undo-default" => {
            let report = takeover::undo_all()?;
            println!("{}", if report.changed { "Folders open as before." } else { "Nothing to undo." });
            for key in &report.left {
                println!("Changed by someone else since, left as it is: {key}");
            }
            Ok(if report.left.is_empty() { 0 } else { 2 })
        }
        _ => {
            let (text, code) = match Status::both([takeover::state(Part::Folders, &exe)?, takeover::state(Part::WinE, &exe)?]) {
                Status::On => ("yes", 0),
                Status::Off => ("no", 1),
                Status::Partial => ("partly (run --make-default or --undo-default)", 2),
            };
            println!("{text}");
            Ok(code)
        }
    })();
    done.unwrap_or_else(|e| {
        eprintln!("files: {e}");
        // Apart from the answers of `--is-default`.
        3
    })
}

/// The options that open no window: the exit code. `None` for everything else.
pub fn command(args: &[String]) -> Option<i32> {
    Some(match args.first()?.as_str() {
        "--version" => {
            println!("Files {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "--help" | "/?" => {
            println!("{HELP}");
            0
        }
        "--render" => render::run(&args[1..]).map_or_else(
            |e| {
                eprintln!("files: {e}");
                1
            },
            |()| 0,
        ),
        what @ ("--make-default" | "--undo-default" | "--is-default") => default_folder_program(what),
        _ => return None,
    })
}
