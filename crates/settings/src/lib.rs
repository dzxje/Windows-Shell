//! The settings of Windows Shell. What is public here needs no Windows: the pages and their rows, the search, and how the
//! settings of the other parts are read and written.

pub mod catalog;
pub mod config;
pub mod demo;
pub mod facts;
pub mod page;
pub mod search;

// The rest speaks of these by the name of the crate.
extern crate self as settings;

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod render;
#[cfg(windows)]
mod state;
#[cfg(windows)]
mod sys;
#[cfg(windows)]
mod view;
#[cfg(windows)]
mod worker;

#[cfg(windows)]
const HELP: &str = "settings [option]
  (nothing)                          open the window
  --page overview|taskbar|files|look|sound|system|about
  --render <page> out.png [light] [vi|en] [scale=2] [size=980x680]
                                     the page can also be question or search
  --version
  --help";

/// Shows the window, and returns when it is closed.
#[cfg(windows)]
pub fn open(args: &[String]) -> windows::core::Result<()> {
    use files_core::text::Lang;
    let page = args.iter().position(|a| a == "--page").and_then(|i| args.get(i + 1)).and_then(|p| catalog::Page::from_id(p));
    let lang = args.iter().find_map(|a| match a.as_str() {
        "vi" => Some(Lang::Vi),
        "en" => Some(Lang::En),
        _ => None,
    });
    app::run(page.unwrap_or_default(), lang)
}

/// The options that open no window: the exit code. `None` for everything else.
#[cfg(windows)]
pub fn command(args: &[String]) -> Option<i32> {
    let wrong = |what: &str| {
        eprintln!("unknown option: {what}\n{HELP}");
        2
    };
    Some(match args.first()?.as_str() {
        "vi" | "en" => return None,
        "--page" => match args.get(1) {
            Some(p) if catalog::Page::from_id(p).is_none() => wrong(p),
            _ => return None,
        },
        "--render" => match render::run(&args[1..]) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{}", e.message());
                1
            }
        },
        "--version" => {
            println!("Settings {}", env!("CARGO_PKG_VERSION"));
            0
        }
        "--help" | "-h" | "/?" => {
            println!("{HELP}");
            0
        }
        other => wrong(other),
    })
}
