//! An invented computer, for pictures and tests.
use crate::config::FilesConfig;
use crate::facts::{Facts, Looks, Machine, Parts, Program, Sound};
use takeover::Status;

pub fn facts() -> Facts {
    let program = |name: &str| Program { path: Some(format!(r"C:\Users\an\AppData\Local\Programs\WindowsShell\{name}")), version: Some("0.6.0".into()) };
    Facts {
        machine: Some(Machine {
            name: "MAY-CUA-AN".into(),
            windows: "Windows 11 Pro 24H2 (build 26100.2000)".into(),
            processor: "Example Processor 8-Core 3.20GHz".into(),
            memory: 16 << 30,
            drive: "C:".into(),
            disk_free: 212 << 30,
            disk_total: 475 << 30,
        }),
        parts: Some(Parts {
            shell: program("barely.exe"),
            shell_running: true,
            shell_autostart: true,
            files: program("files.exe"),
            tasks: program("tasks.exe"),
            buttons: program("buttons.exe"),
            buttons_on: false,
            buttons_skip: vec![],
            setup: Some(r"C:\Users\an\AppData\Local\Programs\WindowsShell\setup.exe".into()),
            default: Some(Status::Off),
            win_e: Some(Status::On),
        }),
        files_config: Some(FilesConfig::default()),
        looks: Some(Looks { apps_dark: true, system_dark: true, transparency: true }),
        sound: Some(Sound { volume: 0.42, muted: false, devices: vec![("a".into(), "Loa (Realtek Audio)".into()), ("b".into(), "Tai nghe Bluetooth".into())], device: "a".into() }),
        left: vec![],
    }
}
