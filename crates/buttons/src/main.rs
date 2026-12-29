//! Lays a small window with three round buttons over the buttons of every other window. Nothing of those programs is changed or
//! loaded into: a patch follows its window, looks like the title bar beside it, and passes on what is pressed. When this program
//! ends the patches are gone, and what was there all the time can be seen again.
#![windows_subsystem = "windows"]
#[cfg(windows)]
mod over;

#[cfg(windows)]
fn main() {
    let arg = std::env::args().nth(1).unwrap_or_default();
    match arg.as_str() {
        "" => {
            if let Err(e) = over::run() {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        "--quit" => over::quit(),
        "--version" => println!("Buttons {}", env!("CARGO_PKG_VERSION")),
        other => {
            eprintln!("unknown option: {other}\nbuttons [--quit | --version]");
            std::process::exit(2);
        }
    }
}

#[cfg(not(windows))]
fn main() {}
