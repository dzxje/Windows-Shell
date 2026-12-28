//! Our other programs: where they are, whether they run, and asking them to do something.
use settings::config::{Change, FilesConfig};
use settings::facts::{autostart, pick_smooth, program_of, version_of, Parts, Program};
use smooth_platform::util;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};
use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::WindowsAndMessaging::*;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
/// The shell's name in the registry and as a folder, and its file. Installed on its own, later ones are called Barely.
const SHELLS: [(&str, &str); 2] = [("Smooth", "smooth.exe"), ("Barely", "barely.exe")];

fn local() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(PathBuf::from)
}
/// Where `setup.exe` puts the programs.
fn installed() -> Option<PathBuf> {
    Some(local()?.join(r"Programs\WindowsShell"))
}
fn beside() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.to_path_buf())
}
/// Beside this program, or else where the installer puts it.
pub fn find(exe: &str) -> Option<String> {
    [beside(), installed()].into_iter().flatten().map(|d| d.join(exe)).find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned())
}

/// A running shell: its window that hears the system, which is named after its data folder.
struct Running {
    home: String,
    path: Option<String>,
}

fn running() -> Option<Running> {
    unsafe {
        let h: HWND = FindWindowW(w!("SmoothShellHost"), None).ok()?;
        let mut title = [0u16; 1024];
        let n = GetWindowTextW(h, &mut title).max(0) as usize;
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        Some(Running { home: String::from_utf16_lossy(&title[..n]), path: util::process_path(pid) })
    }
}

/// The one `smooth.exe` that everything here speaks to.
fn smooth_path(running: Option<&Running>) -> Option<String> {
    let text = |key: &str, name: &str| util::reg_text(HKEY_CURRENT_USER, key, name).filter(|s| !s.is_empty());
    let join = |dir: PathBuf, exe: &str| dir.join(exe).to_string_lossy().into_owned();
    let mut candidates: Vec<Option<String>> = SHELLS.iter().map(|(name, _)| text(RUN, name).map(|c| program_of(&c).to_string())).collect();
    for (name, exe) in SHELLS {
        candidates.push(text(&format!(r"{UNINSTALL}\{name}"), "InstallLocation").map(|p| join(p.into(), exe)));
        candidates.push(local().map(|l| join(l.join("Programs").join(name), exe)));
    }
    candidates.extend([beside(), installed()].map(|d| d.map(|d| join(d, "smooth.exe"))));
    pick_smooth(running.and_then(|r| r.path.clone()), &candidates, |p| Path::new(p).is_file())
}

/// `smooth.exe`, speaking to the copy that runs even if that one keeps its data elsewhere.
fn smooth(path: &str, running: Option<&Running>) -> Command {
    let mut c = Command::new(path);
    if let Some(dir) = Path::new(path).parent() {
        c.current_dir(dir);
    }
    if let Some(r) = running.filter(|r| !r.home.is_empty() && !Path::new(&r.home).as_os_str().eq_ignore_ascii_case(util::data_dir().as_os_str())) {
        c.env("SMOOTH_HOME", &r.home);
    }
    c
}

/// Versions by file, so that each program is asked once for as long as it stays the same.
#[derive(Default)]
pub struct Versions(HashMap<String, (Option<SystemTime>, Option<String>)>);

impl Versions {
    fn program(&mut self, path: Option<String>) -> Program {
        let version = path.as_ref().and_then(|p| {
            let written = std::fs::metadata(p).and_then(|m| m.modified()).ok();
            if let Some((at, v)) = self.0.get(p) {
                if *at == written {
                    return v.clone();
                }
            }
            let v = util::output(Path::new(p), &["--version"], Duration::from_secs(3)).and_then(|o| version_of(&o));
            self.0.insert(p.clone(), (written, v.clone()));
            v
        });
        Program { path, version }
    }
}

fn autostarts() -> bool {
    SHELLS.iter().any(|(name, _)| {
        let run = util::reg_text(HKEY_CURRENT_USER, RUN, name);
        autostart(run.as_deref(), util::reg_bytes(HKEY_CURRENT_USER, APPROVED, name).as_deref())
    })
}

pub fn read(versions: &mut Versions) -> Parts {
    let run = running();
    let files = find("files.exe");
    // Without a copy to compare with, the installed place is asked about: "On" only if it really is that one.
    let asked = files.clone().or_else(|| installed().map(|d| d.join("files.exe").to_string_lossy().into_owned()));
    Parts {
        smooth: versions.program(smooth_path(run.as_ref())),
        smooth_running: run.is_some(),
        smooth_autostart: autostarts(),
        files: versions.program(files),
        tasks: versions.program(find("tasks.exe")),
        setup: installed().map(|d| d.join("setup.exe")).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()),
        default: asked.and_then(|p| takeover::state(&p).ok()),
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

pub fn start_smooth() -> Done {
    // Never a second one.
    if running().is_some() {
        return Ok(());
    }
    let path = smooth_path(None).ok_or_else(|| failed("Không thấy smooth.exe", "smooth.exe was not found", ""))?;
    smooth(&path, None).spawn().map_err(|e| failed("Không khởi động được Smooth", "Smooth could not be started", e))?;
    if wait(|| running().is_some(), Duration::from_secs(8)) {
        Ok(())
    } else {
        Err(failed("Smooth chưa chạy", "Smooth has not come up", ""))
    }
}

pub fn quit_smooth() -> Done {
    let Some(run) = running() else { return Ok(()) };
    let path = smooth_path(Some(&run)).ok_or_else(|| failed("Không thấy smooth.exe", "smooth.exe was not found", ""))?;
    let mut quit = smooth(&path, Some(&run)).arg("--quit").spawn().map_err(|e| failed("Không thoát được Smooth", "Smooth could not be quit", e))?;
    // It comes back when the shell is gone.
    wait(|| !matches!(quit.try_wait(), Ok(None)), Duration::from_secs(15));
    if wait(|| running().is_none(), Duration::from_secs(1)) {
        Ok(())
    } else {
        Err(failed("Smooth vẫn đang chạy", "Smooth is still running", ""))
    }
}

/// A second start of the running shell only opens its settings.
pub fn smooth_settings() -> Done {
    let not = |why: String| failed("Không mở được cài đặt của Smooth", "The settings of Smooth could not be opened", why);
    let run = running().ok_or_else(|| failed("Smooth chưa chạy", "Smooth is not running", ""))?;
    let path = smooth_path(Some(&run)).ok_or_else(|| not(String::new()))?;
    // The window is the shell's; it may come to the front on our behalf.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    smooth(&path, Some(&run)).spawn().map(drop).map_err(|e| not(e.to_string()))
}

/// Through the shell's own code, and then read back from the registry.
pub fn set_autostart(on: bool) -> Done {
    let not = || failed("Không đổi được việc khởi động cùng Windows. Hãy đổi trong cài đặt của Smooth.", "Starting with Windows could not be changed. Change it in Smooth's settings.", "");
    let run = running();
    let path = smooth_path(run.as_ref()).ok_or_else(not)?;
    let mut c = smooth(&path, run.as_ref());
    c.args(["--autostart", if on { "on" } else { "off" }]);
    // A copy that is too old for this ends with an error, and the registry says what is so.
    let ok = util::output_of(&mut c, Duration::from_secs(10)).is_some_and(|o| o.1);
    if ok && autostarts() == on {
        Ok(())
    } else {
        Err(not())
    }
}

pub fn open(exe: &str) -> Done {
    let not = |why: String| failed("Không mở được", "It could not be opened", why);
    let path = find(exe).ok_or_else(|| not(exe.into()))?;
    Command::new(&path).spawn().map(drop).map_err(|e| not(e.to_string()))
}

/// Makes Tệp the program that opens folders, or puts back what was there. The keys that were left alone come back.
pub fn set_default(on: bool) -> Result<Vec<String>, Failed> {
    if on {
        let path = find("files.exe").ok_or_else(|| failed("Không thấy files.exe", "files.exe was not found", ""))?;
        takeover::make_default(&path).map_err(|e| failed("Không đặt được Tệp làm mặc định", "Files could not be made the default", e))?;
        if !matches!(takeover::state(&path), Ok(takeover::Status::On)) {
            return Err(failed("Windows chưa nhận thay đổi", "The change did not take", ""));
        }
        Ok(vec![])
    } else {
        let report = takeover::undo_default().map_err(|e| failed("Không khôi phục được cách mở thư mục", "The way folders open could not be restored", e))?;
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
