//! What Windows says about looks and time, and the small files the window keeps about itself.
use files_core::tabs::View;
use files_core::text::{Civil, Lang};
use smooth_shapes::color::{rgb, Color};
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Time::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    /// Glass is not wanted: transparency off, high contrast, battery saver or a remote session.
    pub solid: bool,
    pub animations: bool,
    pub accent: Color,
    /// High contrast: outlines where there would be only shades.
    pub contrast: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look { dark: true, solid: false, animations: true, accent: rgb(0x0078d4), contrast: false }
    }
}

fn reg_u32(path: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, path, name, RRF_RT_REG_DWORD, None, Some(&mut value as *mut u32 as _), Some(&mut size)) };
    (r == ERROR_SUCCESS).then_some(value)
}

pub fn read() -> Look {
    const PERSONAL: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let mut animations = BOOL(1);
    let mut contrast = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let mut power = SYSTEM_POWER_STATUS::default();
    let (high, saver, remote) = unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut animations as *mut _ as _), Default::default());
        let high = SystemParametersInfoW(SPI_GETHIGHCONTRAST, contrast.cbSize, Some(&mut contrast as *mut _ as _), Default::default()).is_ok() && contrast.dwFlags.contains(HCF_HIGHCONTRASTON);
        let saver = GetSystemPowerStatus(&mut power).is_ok() && power.SystemStatusFlag == 1;
        (high, saver, GetSystemMetrics(SM_REMOTESESSION) != 0)
    };
    // Kept as 0xaabbggrr.
    let accent = reg_u32(w!(r"Software\Microsoft\Windows\DWM"), w!("AccentColor")).map_or(Look::default().accent, |c| rgb(c.swap_bytes() >> 8));
    Look {
        dark: reg_u32(PERSONAL, w!("AppsUseLightTheme")) != Some(1),
        solid: reg_u32(PERSONAL, w!("EnableTransparency")) == Some(0) || high || saver || remote,
        animations: animations.as_bool(),
        accent,
        contrast: high,
    }
}

/// Seconds from 1601 to 1970.
const EPOCH: i64 = 11_644_473_600;

fn filetime(secs: i64) -> Option<FILETIME> {
    let ticks = u64::try_from(secs.checked_add(EPOCH)?).ok()?.checked_mul(10_000_000)?;
    Some(FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 })
}

/// UTC seconds as seconds on the user's own clock, with the daylight saving of that day.
pub fn local(secs: i64) -> i64 {
    let convert = || -> Option<i64> {
        let ft = filetime(secs)?;
        let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        let mut back = FILETIME::default();
        unsafe {
            FileTimeToSystemTime(&ft, &mut utc).ok()?;
            SystemTimeToTzSpecificLocalTime(None, &utc, &mut here).ok()?;
            SystemTimeToFileTime(&here, &mut back).ok()?;
        }
        let ticks = (back.dwHighDateTime as u64) << 32 | back.dwLowDateTime as u64;
        Some((ticks / 10_000_000) as i64 - EPOCH)
    };
    convert().unwrap_or(secs)
}

pub fn now() -> i64 {
    let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    local(utc)
}

/// A file's time as the list shows it.
pub fn date(modified: i64, now: i64, lang: Lang) -> String {
    if modified == 0 {
        return "—".into();
    }
    files_core::text::date(Civil::from_local(local(modified)), Civil::from_local(now), lang)
}

pub fn decimal(lang: Lang) -> char {
    match lang {
        Lang::Vi => ',',
        Lang::En => '.',
    }
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("Smooth").join("Files")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub lang: Lang,
    pub view: View,
    pub details: bool,
    pub hidden: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { lang: Lang::Vi, view: View::List, details: false, hidden: false }
    }
}

impl Config {
    /// `key=value` lines; anything not understood keeps its default.
    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match (k.trim(), v.trim()) {
                ("view", "grid") => c.view = View::Grid,
                ("view", "list") => c.view = View::List,
                // Under its old name `details` it was on for everyone who had not chosen.
                ("pane", v) => c.details = v == "1",
                ("hidden", v) => c.hidden = v == "1",
                _ => {}
            }
        }
        c
    }
    pub fn text(&self) -> String {
        format!("view={}\npane={}\nhidden={}\n", if self.view == View::Grid { "grid" } else { "list" }, self.details as u8, self.hidden as u8)
    }
    pub fn load() -> Config {
        let kept = std::fs::read_to_string(data_dir().join("config.txt")).map_or_else(|_| Config::default(), |t| Config::parse(&t));
        // Not kept there: Vietnamese where Windows is, English everywhere else.
        Config { lang: if smooth_platform::util::shown_language() == "vi" { Lang::Vi } else { Lang::En }, ..kept }
    }
    pub fn save(&self) {
        save("config.txt", &self.text());
    }
}

/// Writes a file of our own beside the old one and swaps it in.
pub fn save(name: &str, text: &str) {
    let dir = data_dir();
    let temp = dir.join(format!("{name}.{}.new", std::process::id()));
    if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&temp, text).is_ok() && std::fs::rename(&temp, dir.join(name)).is_err() {
        let _ = std::fs::remove_file(&temp);
    }
}

/// Where the window was: position and size in screen pixels (restored size), and whether it was maximised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub maximised: bool,
}

impl Spot {
    pub fn parse(text: &str) -> Option<Spot> {
        let mut n = text.split_whitespace().map(|s| s.parse::<i32>().ok());
        let mut next = || n.next().flatten();
        let s = Spot { x: next()?, y: next()?, w: next()?, h: next()?, maximised: next()? != 0 };
        (s.w > 0 && s.h > 0 && s.w < 32_000 && s.h < 32_000 && s.x.abs() < 100_000 && s.y.abs() < 100_000).then_some(s)
    }
    pub fn text(&self) -> String {
        format!("{} {} {} {} {}", self.x, self.y, self.w, self.h, self.maximised as u8)
    }
}

pub fn crash_hook() {
    std::panic::set_hook(Box::new(|info| {
        save("crash.txt", &format!("{}\n{info}\n{}\n", env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture()));
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_and_place_survive_a_round_trip() {
        let c = Config { lang: Lang::Vi, view: View::Grid, details: true, hidden: true };
        assert_eq!(Config::parse(&c.text()), c);
        assert_eq!(Config::parse("nonsense\nview=42"), Config::default());
        let s = Spot { x: -1900, y: 20, w: 1180, h: 720, maximised: true };
        assert_eq!(Spot::parse(&s.text()), Some(s));
        assert_eq!(Spot::parse("1 2 -3 4 0"), None);
        assert_eq!(Spot::parse(""), None);
    }
}
