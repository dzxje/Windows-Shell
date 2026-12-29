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
use smooth_platform::{appbar, one, own, taskbar, util};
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
  --instead [on | off]
                whether it takes the place of Explorer from the next sign-in on
  --explorer    Explorer again, now and from now on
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
/// or beside the installed one, ends only its own.
fn quit_buttons() {
    if over::here() || util::var("HOME").is_none() && util::var("TEST").is_none() {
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
        // The installer starts it without options, also where it is the shell.
        "" if own::is_on() && !own::shell_runs() => be_the_shell(),
        own::FLAG => be_the_shell(),
        "" | "--try" => run(first == "--try"),
        "--render" => {
            if let Err(e) = render::run(&args[1..]) {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--guard" => guard::detach(arg(1).parse().unwrap_or(0), arg(2) == own::FLAG),
        "--watch" => guard::watch(arg(1).parse().unwrap_or(0), arg(2) == own::FLAG),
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
        // The switch in the settings.
        "--instead" => match arg(1) {
            "on" => quietly(own::turn_on(&std::env::current_exe().unwrap_or_default()).map_err(|e| e.message())),
            "off" => own::turn_off(),
            _ => println!("{}", if own::is_on() { "on" } else { "off" }),
        },
        // At once; without a running shell of ours it only makes sure of the next time.
        "--explorer" => {
            if desktop::there() && win::call(win::Call::Explorer).is_some() {
                guard::left(Duration::from_secs(15));
            } else {
                own::give_back(Duration::from_secs(30));
            }
        }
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

/// Takes the place of Explorer, for as long as that goes well.
fn be_the_shell() {
    if own::shell_runs() {
        // Started by hand.
        return run(false);
    }
    // Twice, or the one before is about to end.
    if win::call(win::Call::Show).is_some() && !guard::left(Duration::from_millis(1500)) {
        return;
    }
    own::wait_for_place(Duration::from_secs(5));
    if !own::may_start() {
        own::give_back(Duration::from_secs(30));
        return;
    }
    own::begin();
    own::hide_minimised();
    appbar::apply();
    // Behind the scenes until there is something to see.
    one::aside("desktop", || {
        // One that breaks down comes back, but not in circles.
        for _ in 0..5 {
            let _ = desktop::run(|h| {
                own::set_window(h);
            });
            if !one::mended() {
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
    util::thread("sign in", || {
        for _ in 0..200 {
            if one::there() && desktop::there() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        own::ready();
        own::start_programs();
        std::thread::sleep(Duration::from_secs(60));
        if one::answers(Duration::from_secs(5)) {
            own::settled();
        }
    });
    run(false);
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
        guard::start(own::alone());
        if !how.hands_off && buttons::wanted() {
            round_buttons();
        }
    }
    // On a thread of its own, so that its windows go when it ends and those of the others stay.
    let bar = std::thread::Builder::new().name("taskbar".into()).stack_size(4 * 1024 * 1024).spawn(move || app::start(how));
    let ended = bar.map(|t| t.join());
    let mut code = 0;
    match ended {
        Ok(Ok(Ok(after))) => {
            desktop::close();
            if after == app::After::Explorer {
                // Before the guard hears that we are gone, or it would start us again.
                own::turn_off();
            }
            drop(alone);
            match after {
                app::After::Explorer => {
                    // It becomes the shell only when no other window is the desktop.
                    let asked = Instant::now();
                    while desktop::here() && asked.elapsed() < Duration::from_secs(5) {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    own::give_back(Duration::from_secs(30));
                }
                app::After::End => one::close_all(quit_buttons),
                app::After::Stay => {}
            }
        }
        Ok(Ok(Err(e))) => {
            taskbar::give_back(PATIENCE);
            desktop::close();
            drop(alone);
            install::failed(&e);
            one::close_all(quit_buttons);
            code = 1;
        }
        // It broke down.
        _ => {
            smooth_platform::keys::stop();
            smooth_platform::tray::stop();
            smooth_platform::audio::stop_listening();
            taskbar::give_back(PATIENCE);
            desktop::close();
            drop(alone);
            code = guard::PANIC as i32;
            // The guard starts a new one when this process ends, but windows may still be busy here.
            if !one::windows_of(std::process::id()).is_empty() {
                code = 0;
                quit_buttons();
                // As the guard does: not in circles.
                if !trial && !own::alone() && since.elapsed() > Duration::from_secs(60) {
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
