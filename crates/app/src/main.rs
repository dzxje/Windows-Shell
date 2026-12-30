//! Windows Shell: one program, and as far as possible one process. Started alone it is the taskbar; with `--files`, `--tasks` or
//! `--settings` it opens that window, in the process of the taskbar if there is one.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use smooth_platform::one::{self, Kind};
use std::path::Path;
use windows::core::{h, HSTRING};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_SETFOREGROUND};

/// Shows a window on this thread and returns when it is closed.
fn show(kind: Kind, args: &[String], dir: &Path) {
    let done = match kind {
        Kind::Files => files::open(args, dir),
        Kind::Tasks => tasks::open(args),
        Kind::Settings => settings::open(args),
    };
    if let Err(e) = done {
        unsafe { MessageBoxW(None, &HSTRING::from(e.to_string()), h!("Windows Shell"), MB_ICONERROR | MB_SETFOREGROUND) };
    }
}

fn window(kind: Kind, args: &[String]) {
    let apart = args.iter().any(|a| a == one::APART) || smooth_platform::util::var("APART").is_some();
    let rest: Vec<String> = args.iter().filter(|a| *a != one::APART).cloned().collect();
    let command = match kind {
        Kind::Files => files::command(&rest),
        Kind::Tasks => tasks::command(&rest),
        Kind::Settings => settings::command(&rest),
    };
    if let Some(code) = command {
        std::process::exit(code);
    }
    if kind == Kind::Files && files::elsewhere(&rest) {
        return;
    }
    let dir = std::env::current_dir().unwrap_or_default();
    let whole: Vec<String> = [kind.flag().to_string()].into_iter().chain(rest.iter().cloned()).collect();
    if apart || !one::hand_over(&whole, &dir) {
        show(kind, &rest, &dir);
        // Windows opened from this one.
        one::alone(None);
    }
}

fn main() {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if !args.is_empty() {
        // A program without a console can still write to the one it was started from.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    smooth_shell::crash_hook();
    one::opener(show);
    match args.first().and_then(|a| Kind::of(a)) {
        Some(kind) => window(kind, &args[1..]),
        // Only the desktop, to try it.
        None if args.first().is_some_and(|a| a == "--desktop") => {
            if let Err(e) = desktop::run(|_| {}) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        None => smooth_shell::main(&args),
    }
}
