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

/// The parts of this program, and how it is woven into Windows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    /// Where the program is.
    pub path: String,
    pub shell_running: bool,
    pub shell_autostart: bool,
    /// It is to take the place of Explorer from the next time the user signs in.
    pub instead: bool,
    /// It has done so now.
    pub alone: bool,
    /// Whether the round buttons lie over those of other windows.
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_11_is_called_so() {
        assert_eq!(windows_name("Windows 10 Pro", "24H2", "26100", Some(2033)), "Windows 11 Pro 24H2 (build 26100.2033)");
        assert_eq!(windows_name("Windows 10 Pro", "22H2", "19045", None), "Windows 10 Pro 22H2 (build 19045)");
        assert_eq!(windows_name("", "", "", None), "Windows");
    }
}
