#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The settings of Windows Shell.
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

const HELP: &str = "settings [option]
  (nothing)                          open the window
  --page overview|taskbar|files|look|sound|system|about
  --render <page> out.png [light] [vi|en] [scale=2] [size=980x680]
                                     the page can also be question or search
  --version
  --help";

#[cfg(windows)]
fn main() {
    use files_core::text::Lang;
    use settings::catalog::Page;
    use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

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
    match args.first().map_or("", |s| s.as_str()) {
        first @ ("" | "vi" | "en" | "--page") => {
            let page = match args.get(1) {
                Some(p) if first == "--page" => Page::from_id(p).unwrap_or_else(|| wrong(p)),
                _ => Page::default(),
            };
            if let Err(e) = app::run(page, lang) {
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
        "--version" => println!("Settings {}", env!("CARGO_PKG_VERSION")),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        other => wrong(other),
    }
}

#[cfg(windows)]
fn wrong(what: &str) -> ! {
    eprintln!("unknown option: {what}\n{HELP}");
    std::process::exit(2);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("{HELP}");
}
