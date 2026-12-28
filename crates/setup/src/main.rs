//! `setup.exe`: installs the programs lying beside it for the current user, and removes them again. No administrator needed.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod dialog;
#[cfg(windows)]
mod install;
#[cfg(windows)]
mod running;

const HELP: &str = "setup [--install | --uninstall | --restore] [--quiet] [--default-files] [--forget-settings]
  (nothing)          ask what to do
  --install          install or update, from the files beside this one
  --uninstall        remove it again; settings are kept
  --restore          only: let folders open as they did before
  --quiet            no windows; the answer is printed and the exit code tells
  --default-files    with --install: open folders with Files
  --forget-settings  with --uninstall: delete the settings too";

#[cfg(windows)]
fn main() {
    use setup::{options, Action};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    // Without a console of its own the answers go to the one that ran it.
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        // Shortcuts are written by a COM object.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let vi = dialog::vietnamese();
    let Some(mut o) = options(&args) else {
        println!("{HELP}");
        std::process::exit(2);
    };
    if o.action.is_none() {
        match dialog::choose(vi, o.default_files) {
            Some((action, default_files)) => (o.action, o.default_files) = (Some(action), default_files),
            None => return,
        }
    } else if o.action == Some(Action::Uninstall) && !o.quiet && !dialog::confirm_uninstall(vi) {
        return;
    }
    let outcome = match o.action {
        Some(Action::Install) => install::install(&o, vi),
        Some(Action::Uninstall) => install::uninstall(&o, vi),
        Some(Action::Restore) => install::restore(vi),
        None => return,
    };
    let (text, code, after) = match outcome {
        Ok(done) => (done.text, done.code, done.after),
        Err(e) => (e, 1, None),
    };
    if o.quiet {
        println!("{text}");
    } else {
        dialog::tell(&text, code == 1);
    }
    if let Some(mut command) = after {
        if let Err(e) = command.spawn() {
            println!("{e}");
        }
    }
    std::process::exit(code);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("{HELP}");
}
