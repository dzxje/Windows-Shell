//! The other parts of this program: whether they run, and asking them to do something.
use buttons::over;
use settings::config::{Change, FilesConfig};
use settings::facts::Parts;
use smooth_platform::one::{self, Call, Kind};
use smooth_platform::{own, util};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use takeover::Part;

fn local() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(PathBuf::from)
}
/// Where `setup.exe` puts the program.
fn installed() -> Option<PathBuf> {
    Some(local()?.join(r"Programs\WindowsShell"))
}
fn me() -> String {
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn read() -> Parts {
    let path = me();
    Parts {
        shell_running: one::there(),
        shell_autostart: one::starts(),
        instead: own::is_on(),
        alone: one::there() && desktop::there(),
        buttons_on: over::there(),
        buttons_skip: skip_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| buttons::skips(&t).into_iter().collect()).unwrap_or_default(),
        setup: installed().map(|d| d.join("setup.exe")).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()),
        default: takeover::state(Part::Folders, &path).ok(),
        win_e: takeover::state(Part::WinE, &path).ok(),
        path,
    }
}

/// What went wrong, in Vietnamese and English, and what Windows said.
pub struct Failed(pub [&'static str; 2], pub String);
type Done = Result<(), Failed>;

fn failed(vi: &'static str, en: &'static str, why: impl std::fmt::Display) -> Failed {
    Failed([vi, en], why.to_string())
}

fn wait(mut until: impl FnMut() -> bool, patience: Duration) -> bool {
    let end = Instant::now() + patience;
    while !until() {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// The taskbar, or the buttons alone, in a process that does not end with this window.
fn begin(options: &[&str]) -> std::io::Result<()> {
    Command::new(me()).args(options).current_dir(std::env::temp_dir()).spawn().map(drop)
}

pub fn start_shell() -> Done {
    // Never a second one.
    if one::there() {
        return Ok(());
    }
    begin(&[]).map_err(|e| failed("Không bật được thanh tác vụ", "The taskbar could not be turned on", e))?;
    if wait(one::there, Duration::from_secs(8)) {
        Ok(())
    } else {
        Err(failed("Thanh tác vụ chưa chạy", "The taskbar has not come up", ""))
    }
}

/// This window may be in the same process, which goes on for it.
pub fn quit_shell() -> Done {
    if one::call(Call::Leave).is_none() || wait(|| !one::there(), Duration::from_secs(15)) {
        Ok(())
    } else {
        Err(failed("Thanh tác vụ vẫn đang chạy", "The taskbar is still running", ""))
    }
}

pub fn shell_settings() -> Done {
    one::call(Call::Show).map(drop).ok_or_else(|| failed("Thanh tác vụ chưa chạy", "The taskbar is not running", ""))
}

/// Writes what the taskbar's own switch writes, and then reads it back.
pub fn set_autostart(on: bool) -> Done {
    let not = |why: String| failed("Không đổi được việc khởi động cùng Windows", "Starting with Windows could not be changed", why);
    one::set_starts(on, buttons::wanted()).map_err(|e| not(e.message()))?;
    if one::starts() == on {
        Ok(())
    } else {
        Err(not(String::new()))
    }
}

/// Whether we are the shell from the next time on. Nothing happens before that.
pub fn set_instead(on: bool) -> Done {
    if on {
        own::turn_on(Path::new(&me())).map_err(|e| failed("Không đặt được Windows Shell thay Explorer", "Windows Shell could not be put in the place of Explorer", e.message()))?;
    } else {
        own::turn_off();
    }
    if own::is_on() == on {
        Ok(())
    } else {
        Err(failed("Windows chưa nhận thay đổi", "The change did not take", ""))
    }
}
/// Explorer at once.
pub fn explorer_now() -> Done {
    one::call(Call::Explorer).map(drop).ok_or_else(|| failed("Thanh tác vụ chưa chạy", "The taskbar is not running", ""))
}

fn skip_file() -> Option<PathBuf> {
    Some(local()?.join("WindowsShell").join(buttons::SKIP_FILE))
}
fn buttons_start() -> Done {
    let not = |why: String| failed("Không bật được nút tròn", "The round buttons could not be switched on", why);
    if one::call(Call::Buttons).is_none() {
        begin(&[one::BUTTONS]).map_err(|e| not(e.to_string()))?;
    }
    if wait(over::there, Duration::from_secs(5)) {
        Ok(())
    } else {
        Err(not(String::new()))
    }
}
fn buttons_stop() -> Done {
    over::quit();
    if over::there() {
        Err(failed("Không tắt được nút tròn", "The round buttons could not be switched off", ""))
    } else {
        Ok(())
    }
}
/// Round buttons over those of every window, now and after the next start.
pub fn set_buttons(on: bool) -> Done {
    let not = |why: String| failed("Nút tròn sẽ không giữ lựa chọn này sau khi khởi động lại", "The round buttons will not keep this choice after a restart", why);
    // Read before the entries it may still depend on are written anew.
    let bar = one::starts();
    buttons::want(on).map_err(|e| not(e.to_string()))?;
    let kept = one::set_starts(bar, on).map_err(|e| not(e.message()));
    if on {
        buttons_start()?;
    } else {
        buttons_stop()?;
    }
    kept
}
/// Forgets the programs that keep their own.
pub fn buttons_everywhere() -> Done {
    if let Some(Err(e)) = skip_file().map(std::fs::remove_file) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(failed("Không xóa được danh sách", "The list could not be deleted", e));
        }
    }
    // They read the list when they start.
    if over::there() {
        buttons_stop().and_then(|()| buttons_start())
    } else {
        Ok(())
    }
}

pub fn open(kind: Kind) -> Done {
    if one::start(kind, &[]) {
        Ok(())
    } else {
        Err(failed("Không mở được", "It could not be opened", kind.flag()))
    }
}

/// Everything as it was before Tệp.
pub fn restore() -> Result<Vec<String>, Failed> {
    takeover::undo_all().map(|r| r.left).map_err(|e| failed("Không khôi phục được cách mở thư mục", "The way folders open could not be restored", e))
}
/// Makes Tệp the program that opens folders, or that Win+E opens, or puts back what was there. The keys that were left alone come back.
pub fn set_default(part: Part, on: bool) -> Result<Vec<String>, Failed> {
    if on {
        let path = me();
        takeover::make_default(part, &path).map_err(|e| failed("Không đặt được Tệp làm mặc định", "Files could not be made the default", e))?;
        if !matches!(takeover::state(part, &path), Ok(takeover::Status::On)) {
            return Err(failed("Windows chưa nhận thay đổi", "The change did not take", ""));
        }
        Ok(vec![])
    } else {
        let report = takeover::undo_default(part).map_err(|e| failed("Không khôi phục được cách mở thư mục", "The way folders open could not be restored", e))?;
        Ok(report.left)
    }
}

pub fn uninstall() -> Done {
    let not = |why: String| failed("Không chạy được trình gỡ cài đặt", "The uninstaller could not be run", why);
    let setup = installed().map(|d| d.join("setup.exe")).filter(|p| p.is_file()).ok_or_else(|| not("setup.exe".into()))?;
    // Not from the folder that is to be removed.
    Command::new(setup).arg("--uninstall").current_dir(std::env::temp_dir()).spawn().map(drop).map_err(|e| not(e.to_string()))
}

pub fn open_address(address: &str) -> Done {
    if util::open(address) {
        Ok(())
    } else {
        Err(failed("Windows không mở được", "Windows could not open it", address))
    }
}

fn config_file() -> Option<PathBuf> {
    Some(local()?.join(r"Smooth\Files\config.txt"))
}
/// Empty if there is none yet; `None` if it is there and cannot be read.
fn config_text(path: &Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(String::new()),
        Err(_) => None,
    }
}
pub fn files_config() -> Option<FilesConfig> {
    config_text(&config_file()?).map(|t| FilesConfig::parse(&t))
}
/// Changes one choice and leaves every other line as it is.
pub fn change_files(change: Change) -> Done {
    let not = |why: String| failed("Không ghi được cài đặt của Tệp", "The setting of Files could not be written", why);
    let path = config_file().ok_or_else(|| not("LOCALAPPDATA".into()))?;
    let text = config_text(&path).ok_or_else(|| not("config.txt".into()))?;
    let write = || -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Beside the old one and swapped in.
        let temp = path.with_extension(format!("{}.new", std::process::id()));
        std::fs::write(&temp, change.apply(&text))?;
        std::fs::rename(&temp, &path).inspect_err(|_| drop(std::fs::remove_file(&temp)))
    };
    write().map_err(|e| not(e.to_string()))?;
    if files_config().is_some_and(|c| change.holds(c)) {
        Ok(())
    } else {
        Err(not(String::new()))
    }
}
