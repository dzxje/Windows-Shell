#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! A task manager: processes, what the computer is busy with, and what starts with Windows.
mod app;
mod demo;
mod lines;
mod render;
mod state;
mod sys;
mod ui;
mod views;
mod worker;

use tasks_core::text::Lang;
use window::look;
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

const HELP: &str = "tasks [option]
  (nothing)                          open the window
  --page processes|performance|history|startup|users|details|services
  --render <page> out.png [light] [vi|en] [scale=2] [size=980x680]
  --version";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        // A program without a console can still write to the one it was started from.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let lang = args.iter().find_map(|a| match a.as_str() {
        "vi" => Some(Lang::Vi),
        "en" => Some(Lang::En),
        _ => None,
    });
    let page = |i: usize| args.get(i).and_then(|p| render::page(p));
    match args.first().map_or("", |s| s.as_str()) {
        "" | "vi" | "en" | "--page" => {
            if let Err(e) = app::run(page(1).unwrap_or_default(), lang) {
                app::failed(&e);
                std::process::exit(1);
            }
        }
        "--render" => {
            if let Err(e) = render::run(&args[1..]) {
                eprintln!("{}", e.message());
                std::process::exit(1);
            }
        }
        "--version" => println!("Tasks {}", env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    }
}
