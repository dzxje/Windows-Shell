//! The round buttons as the program of their own that they were up to 0.6.0-vi.7. The check of the installer moves over from it.
#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() {
    let done = match std::env::args().nth(1).as_deref() {
        None => buttons::over::run().is_ok(),
        Some("--quit") => {
            buttons::over::quit();
            true
        }
        // It knew no other option.
        Some(_) => false,
    };
    std::process::exit(if done { 0 } else { 2 });
}
#[cfg(not(windows))]
fn main() {}
