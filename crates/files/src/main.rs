//! Tệp: a light file manager in the look of the bar.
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

use files_core::path::{self, normalize, Place};
use takeover::{Open, Part, Status};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

const HELP: &str = "files [folder]\nfiles /select,<path>\nfiles --make-default | --undo-default | --is-default\nfiles --render <view> out.png [light] [vi|en] [scale=2]\nfiles --version\nfiles --help";

/// A folder named on the command line, taken from where the command was given.
fn folder(arg: &str) -> Place {
    let here = std::env::current_dir().map_or(Place::Drives, |d| Place::Dir(d.to_string_lossy().into_owned()));
    normalize(arg, &here, |v| std::env::var(v).ok()).unwrap_or_else(app::home)
}

/// Shows the window for what was asked, or hands it on to File Explorer.
fn open(args: &[String]) -> windows::core::Result<()> {
    match takeover::parse(args) {
        Open::Usual => app::run(app::home(), None),
        Open::ThisPc => app::run(Place::Drives, None),
        Open::Folder(f) => app::run(folder(&f), None),
        Open::Select(f) => match folder(&f) {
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
            println!("Files {}", env!("CARGO_PKG_VERSION"));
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
        Some(what @ ("--make-default" | "--undo-default" | "--is-default")) => {
            talk();
            std::process::exit(default_folder_program(what));
        }
        _ => open(&args),
    };
    if let Err(e) = result {
        talk();
        eprintln!("files: {e}");
        look::save("crash.txt", &format!("{}\n{e}\n", env!("CARGO_PKG_VERSION")));
        std::process::exit(1);
    }
}
