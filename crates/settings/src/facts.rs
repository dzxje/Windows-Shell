//! What was read from the computer, and the decisions about it that need no Windows.
use crate::config::FilesConfig;
use takeover::Status;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Machine {
    pub name: String,
    pub windows: String,
    pub processor: String,
    /// Bytes; 0 if unknown.
    pub memory: u64,
    pub drive: String,
    pub disk_free: u64,
    pub disk_total: u64,
}

/// One of our programs, where it was found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    pub path: Option<String>,
    pub version: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    pub shell: Program,
    pub shell_running: bool,
    pub shell_autostart: bool,
    pub files: Program,
    pub tasks: Program,
    /// The program that lays round buttons over those of other windows, and whether it runs.
    pub buttons: Program,
    pub buttons_on: bool,
    /// Programs that keep their own.
    pub buttons_skip: Vec<String>,
    /// The installer of an installed Windows Shell.
    pub setup: Option<String>,
    /// Whether folders open with Tệp; `None` if it cannot be told.
    pub default: Option<Status>,
    /// Whether Win+E opens it.
    pub win_e: Option<Status>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Looks {
    pub apps_dark: bool,
    pub system_dark: bool,
    pub transparency: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    /// 0 to 1.
    pub volume: f32,
    pub muted: bool,
    /// Ids and names of the outputs.
    pub devices: Vec<(String, String)>,
    /// The one in use; empty if there is none.
    pub device: String,
}

/// `None` is not read yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub machine: Option<Machine>,
    pub parts: Option<Parts>,
    /// `None` also if the file is there but cannot be read; then nothing is written to it.
    pub files_config: Option<FilesConfig>,
    pub looks: Option<Looks>,
    pub sound: Option<Sound>,
    /// Keys the last restore left alone because somebody else changed them.
    pub left: Vec<String>,
}

/// The name Windows gives itself still says "Windows 10" on Windows 11.
pub fn windows_name(product: &str, display: &str, build: &str, revision: Option<u32>) -> String {
    let new = build.parse::<u32>().is_ok_and(|b| b >= 22000);
    let product = if new { product.replacen("Windows 10", "Windows 11", 1) } else { product.to_string() };
    let mut out = if product.is_empty() { "Windows".to_string() } else { product };
    if !display.is_empty() {
        out += &format!(" {display}");
    }
    if !build.is_empty() {
        let revision = revision.map_or_else(String::new, |r| format!(".{r}"));
        out += &format!(" (build {build}{revision})");
    }
    out
}

/// The same rule as the shell's: an entry that Task Manager has switched off does not count.
pub fn autostart(run: Option<&str>, approved: Option<&[u8]>) -> bool {
    let off = approved.and_then(|b| b.first()).is_some_and(|b| b & 1 != 0);
    !off && run.is_some()
}

/// The name its entry has to have. A copy called smooth.exe may be from before the new name and know only the old one; later ones know both.
pub fn autostart_name(path: &str) -> &'static str {
    let file = path.rsplit('\\').next().unwrap_or(path);
    if file.eq_ignore_ascii_case("smooth.exe") {
        "Smooth"
    } else {
        "Barely"
    }
}

/// Which `barely.exe` to speak to: the one that is running, or else the first of the installed ones that is there.
/// Only one is ever used, so that a second copy is never started beside another.
pub fn pick_shell(running: Option<String>, installed: &[Option<String>], there: impl Fn(&str) -> bool) -> Option<String> {
    running.or_else(|| installed.iter().flatten().find(|p| there(p)).cloned())
}

/// The program of a command line such as `"C:\a b\barely.exe" --try`.
pub fn program_of(command: &str) -> &str {
    let c = command.trim();
    match c.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(rest),
        None => c.to_ascii_lowercase().find(".exe").map_or(c, |i| &c[..i + 4]),
    }
}

/// `Barely 1.2.3` or `Tasks 1.2.3`: the last word, if it looks like a version.
pub fn version_of(output: &str) -> Option<String> {
    let last = output.split_whitespace().last()?;
    last.starts_with(|c: char| c.is_ascii_digit()).then(|| last.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_11_is_called_so() {
        assert_eq!(windows_name("Windows 10 Pro", "24H2", "26100", Some(2033)), "Windows 11 Pro 24H2 (build 26100.2033)");
        assert_eq!(windows_name("Windows 10 Pro", "22H2", "19045", None), "Windows 10 Pro 22H2 (build 19045)");
        assert_eq!(windows_name("", "", "", None), "Windows");
    }
    #[test]
    fn switched_off_in_task_manager_is_off() {
        assert!(autostart(Some("x"), None));
        assert!(autostart(Some("x"), Some(&[2, 0, 0])));
        assert!(!autostart(Some("x"), Some(&[3, 0, 0])));
        assert!(!autostart(None, None));
        assert_eq!(autostart_name(r"C:\Programs\Smooth\Smooth.exe"), "Smooth");
        assert_eq!(autostart_name(r"C:\Smooth\barely.exe"), "Barely");
    }
    #[test]
    fn the_running_copy_wins() {
        let installed = [None, Some("a".to_string()), Some("b".to_string())];
        assert_eq!(pick_shell(Some("r".into()), &installed, |_| true), Some("r".into()));
        assert_eq!(pick_shell(None, &installed, |p| p == "b"), Some("b".into()));
        assert_eq!(pick_shell(None, &installed, |_| false), None);
    }
    #[test]
    fn commands_and_versions() {
        assert_eq!(program_of(r#""C:\a b\barely.exe" --try"#), r"C:\a b\barely.exe");
        assert_eq!(program_of(r"C:\a b\Barely.EXE --try"), r"C:\a b\Barely.EXE");
        assert_eq!(version_of("Barely 0.6.0-vi.6\r\n"), Some("0.6.0-vi.6".into()));
        assert_eq!(version_of("unknown option: --version"), None);
        assert_eq!(version_of(""), None);
    }
}
