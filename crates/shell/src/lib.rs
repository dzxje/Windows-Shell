//! The taskbar, the Start menu and the quick panels.
mod acts;
mod app;
mod clips;
mod drop;
mod guard;
mod hotkeys;
mod icons;
mod input;
mod install;
mod jobs;
mod layout;
mod overlay;
mod pick;
mod render;
mod search;
mod state;
mod surface;
mod take;
mod ui;
mod uia;
mod update;
mod views;
mod win;
mod window;

use buttons::over;
use smooth_core::config::Config;
use smooth_platform::{one, taskbar, util};
use std::path::Path;
use std::time::{Duration, Instant};

const HELP: &str = "WindowsShell [option]
  (nothing)     start, or open the settings of the running copy
  --try         start beside the Windows taskbar: nothing is hidden, only the Windows key is taken
  --files, --tasks, --settings [options]
                open that window; each has a --help of its own
  --buttons     only the round buttons, or with --quit no longer
  --quit        end the running copy, with its windows
  --leave       end only the taskbar
  --restore     bring the Windows taskbar back
  --install, --uninstall
                start setup.exe, which lies beside this program
  --version";

/// How long to wait for Explorer where there is nothing else to do.
const PATIENCE: Duration = Duration::from_secs(2);

/// Starts the round buttons here, if they are not there yet.
fn round_buttons() {
    one::aside("buttons", || {
        // Those of another process would go with it, and only one can lay them over a window.
        over::quit();
        let _ = over::run();
    });
}

/// Ends them, wherever they run. There is one set of them for the whole desktop, so a copy with a folder of its own, for a test
/// or beside the installed one, leaves them alone.
fn quit_buttons() {
    if util::var("HOME").is_none() && util::var("TEST").is_none() {
        over::quit();
    }
}

/// Writes down what went wrong, whatever thread it was on.
pub fn crash_hook() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let text = format!("{} {}\n{p}\n{}\n", smooth_core::APP, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::write(util::data_dir().join("crash.txt"), text);
        before(p);
    }));
}

/// Everything the taskbar can be started with. Returns when there is nothing left to do.
pub fn main(args: &[String]) {
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let first = arg(0);
    let quietly = |r: Result<(), String>| {
        if let Err(e) = r {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let end = |r: windows::core::Result<()>| {
        if let Err(e) = r {
            install::failed(&e);
            std::process::exit(1);
        }
    };
    let chosen = Config::load(&app::file("config.toml")).general.language;
    smooth_core::i18n::set_language(smooth_core::i18n::resolve(&chosen, util::system_look().language));
    match first {
        "" | "--try" => run(first == "--try"),
        "--render" => {
            if let Err(e) = render::run(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--guard" => guard::detach(arg(1).parse().unwrap_or(0)),
        "--watch" => guard::watch(arg(1).parse().unwrap_or(0)),
        "--handover" => update::hand_over(arg(1).parse().unwrap_or(0), arg(2), &args[3.min(args.len())..]),
        "--restore" => taskbar::restore(),
        "--quit" => {
            // Come back only when it is gone, so that whatever follows can start a new one.
            if let Some(pid) = win::call(win::Call::Quit) {
                guard::ended(pid, Duration::from_secs(10));
            }
            // They can run without a taskbar.
            quit_buttons();
        }
        "--leave" => {
            if win::call(win::Call::Leave).is_some() {
                guard::left(Duration::from_secs(10));
            }
        }
        one::BUTTONS if arg(1) == "--quit" => over::quit(),
        one::BUTTONS => {
            if win::call(win::Call::Buttons).is_none() {
                if let Err(e) = over::run() {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        "--install" | "--uninstall" => end(install::setup(first)),
        // For the installer: nothing to do is not a failure.
        "--adopt" => quietly(install::adopt(Path::new(arg(1)))),
        "--let-go" => quietly(install::let_go()),
        "--claude-statusline" => install::claude_line(),
        smooth_core::claude::FLAG => install::claude_hook(),
        "--version" => println!("{}", update::version()),
        "--help" | "-h" | "/?" => println!("{HELP}"),
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    }
}

fn run(trial: bool) {
    let since = Instant::now();
    let alone = loop {
        if let Some(a) = guard::alone() {
            break a;
        }
        // The other copy may be about to end. Then this one takes its place.
        match win::call(win::Call::Show) {
            Some(_) if !guard::left(Duration::from_millis(1500)) => return,
            _ if since.elapsed() > Duration::from_secs(5) => return,
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let screens = util::var("SCREEN").and_then(|s| s.into_string().ok()).map_or(0, |s| s.split(',').filter_map(|n| n.trim().parse::<u32>().ok()).filter(|n| *n < 32).fold(0, |bits, n| bits | 1 << n));
    let how = app::Run { trial, hands_off: util::var("TEST").is_some(), screens };
    if !trial {
        // A copy that did not end properly may have left the taskbar hidden.
        taskbar::give_back(PATIENCE);
        guard::start();
        if !how.hands_off && buttons::wanted() {
            round_buttons();
        }
    }
    // On a thread of its own, so that its windows go when it ends and those of the others stay.
    let bar = std::thread::Builder::new().name("taskbar".into()).stack_size(4 * 1024 * 1024).spawn(move || app::start(how));
    let ended = bar.map(|t| t.join());
    let mut code = 0;
    match ended {
        Ok(Ok(Ok(all))) => {
            drop(alone);
            if all {
                one::close_all();
                if !trial {
                    quit_buttons();
                }
            }
        }
        Ok(Ok(Err(e))) => {
            taskbar::give_back(PATIENCE);
            drop(alone);
            install::failed(&e);
            code = 1;
        }
        // It broke down.
        _ => {
            smooth_platform::keys::stop();
            smooth_platform::tray::stop();
            smooth_platform::audio::stop_listening();
            taskbar::give_back(PATIENCE);
            drop(alone);
            code = guard::PANIC as i32;
            // The guard starts a new one when this process ends, but windows may still be busy here.
            if !one::windows_of(std::process::id()).is_empty() {
                code = 0;
                // As the guard does: not in circles.
                if !trial && since.elapsed() > Duration::from_secs(60) {
                    quit_buttons();
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = std::process::Command::new(exe).spawn();
                    }
                }
            }
        }
    }
    // Windows that are open, or copying files, go on until they are done.
    if code != guard::PANIC as i32 {
        one::alone(None);
    }
    if code != 0 {
        std::process::exit(code);
    }
}
