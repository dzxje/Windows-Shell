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

const HELP: &str = "tasks [option]
  (nothing)                          open the window
  --page processes|performance|history|startup|users|details|services
  --render <page> out.png [light] [vi|en] [scale=2] [size=980x680]
  --version";

fn language(args: &[String]) -> Option<Lang> {
    args.iter().find_map(|a| match a.as_str() {
        "vi" => Some(Lang::Vi),
        "en" => Some(Lang::En),
        _ => None,
    })
}

/// Shows the window, and returns when it is closed.
pub fn open(args: &[String]) -> windows::core::Result<()> {
    let page = args.iter().position(|a| a == "--page").and_then(|i| args.get(i + 1)).and_then(|p| render::page(p));
    app::run(page.unwrap_or_default(), language(args))
}

/// The options that open no window: the exit code. `None` for everything else.
pub fn command(args: &[String]) -> Option<i32> {
    Some(match args.first()?.as_str() {
        "vi" | "en" | "--page" => return None,
        "--render" => match render::run(&args[1..]) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{}", e.message());
                1
            }
        },
        "--version" => {
            println!("Tasks {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "--help" | "-h" | "/?" => {
            println!("{HELP}");
            0
        }
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            2
        }
    })
}
