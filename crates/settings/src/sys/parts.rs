//! Our other programs: where they are, whether they run, and asking them to do something.
use settings::config::{Change, FilesConfig};
use settings::facts::{autostart, autostart_name, pick_shell, program_of, version_of, Parts, Program};
use smooth_platform::util;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};
use takeover::Part;
use windows::core::{w, HSTRING};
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

/// The one `barely.exe` that everything here speaks to.
fn shell_path(running: Option<&Running>) -> Option<String> {
    let text = |key: &str, name: &str| util::reg_text(HKEY_CURRENT_USER, key, name).filter(|s| !s.is_empty());
    let join = |dir: PathBuf, exe: &str| dir.join(exe).to_string_lossy().into_owned();
    let mut candidates: Vec<Option<String>> = SHELLS.iter().map(|(name, _)| text(RUN, name).map(|c| program_of(&c).to_string())).collect();
    for (name, exe) in SHELLS {
        candidates.push(text(&format!(r"{UNINSTALL}\{name}"), "InstallLocation").map(|p| join(p.into(), exe)));
        candidates.push(local().map(|l| join(l.join("Programs").join(name), exe)));
    }
    candidates.extend([beside(), installed()].map(|d| d.map(|d| join(d, "barely.exe"))));
    pick_shell(running.and_then(|r| r.path.clone()), &candidates, |p| Path::new(p).is_file())
}

/// `barely.exe`, speaking to the copy that runs even if that one keeps its data elsewhere.
fn shell(path: &str, running: Option<&Running>) -> Command {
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
        shell: versions.program(shell_path(run.as_ref())),
        shell_running: run.is_some(),
        shell_autostart: autostarts(),
        files: versions.program(files),
        tasks: versions.program(find("tasks.exe")),
        buttons: versions.program(find("buttons.exe")),
        buttons_on: buttons_run(),
        buttons_skip: skip_file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| buttons::skips(&t).into_iter().collect()).unwrap_or_default(),
        setup: installed().map(|d| d.join("setup.exe")).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()),
        default: asked.as_ref().and_then(|p| takeover::state(Part::Folders, p).ok()),
        win_e: asked.and_then(|p| takeover::state(Part::WinE, &p).ok()),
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

pub fn start_shell() -> Done {
    // Never a second one.
    if running().is_some() {
        return Ok(());
    }
    let path = shell_path(None).ok_or_else(|| failed("Không thấy barely.exe", "barely.exe was not found", ""))?;
    shell(&path, None).spawn().map_err(|e| failed("Không khởi động được Barely", "Barely could not be started", e))?;
    if wait(|| running().is_some(), Duration::from_secs(8)) {
        Ok(())
    } else {
        Err(failed("Barely chưa chạy", "Barely has not come up", ""))
    }
}

pub fn quit_shell() -> Done {
    let Some(run) = running() else { return Ok(()) };
    let path = shell_path(Some(&run)).ok_or_else(|| failed("Không thấy barely.exe", "barely.exe was not found", ""))?;
    let mut quit = shell(&path, Some(&run)).arg("--quit").spawn().map_err(|e| failed("Không thoát được Barely", "Barely could not be quit", e))?;
    // It comes back when the shell is gone.
    wait(|| !matches!(quit.try_wait(), Ok(None)), Duration::from_secs(15));
    if wait(|| running().is_none(), Duration::from_secs(1)) {
        Ok(())
    } else {
        Err(failed("Barely vẫn đang chạy", "Barely is still running", ""))
    }
}

/// A second start of the running shell only opens its settings.
pub fn shell_settings() -> Done {
    let not = |why: String| failed("Không mở được cài đặt của Barely", "The settings of Barely could not be opened", why);
    let run = running().ok_or_else(|| failed("Barely chưa chạy", "Barely is not running", ""))?;
    let path = shell_path(Some(&run)).ok_or_else(|| not(String::new()))?;
    // The window is the shell's; it may come to the front on our behalf.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    shell(&path, Some(&run)).spawn().map(drop).map_err(|e| not(e.to_string()))
}

/// Writes what the shell's own switch writes, because not every copy can be asked to, and then reads it back.
pub fn set_autostart(on: bool) -> Done {
    let not = |why: String| failed("Không đổi được việc khởi động cùng Windows. Hãy đổi trong cài đặt của Barely.", "Starting with Windows could not be changed. Change it in Barely's settings.", why);
    // Which one to start has to be known before anything is taken away.
    let entry = match on {
        true => Some(shell_path(running().as_ref()).ok_or_else(|| not(String::new()))?),
        false => None,
    };
    for (name, _) in SHELLS {
        util::reg_delete(HKEY_CURRENT_USER, APPROVED, name);
        util::reg_delete(HKEY_CURRENT_USER, RUN, name);
    }
    if let Some(path) = entry {
        util::reg_set_text(HKEY_CURRENT_USER, RUN, autostart_name(&path), &format!("\"{path}\"")).map_err(|e| not(e.message()))?;
    }
    if autostarts() == on {
        Ok(())
    } else {
        Err(not(String::new()))
    }
}

fn skip_file() -> Option<PathBuf> {
    Some(local()?.join("WindowsShell").join(buttons::SKIP_FILE))
}
fn buttons_run() -> bool {
    unsafe { FindWindowW(&HSTRING::from(buttons::HOST), None) }.is_ok()
}
fn buttons_start(path: &str) -> Done {
    let not = |why: String| failed("Không bật được nút tròn", "The round buttons could not be switched on", why);
    Command::new(path).current_dir(std::env::temp_dir()).spawn().map_err(|e| not(e.to_string()))?;
    if wait(buttons_run, Duration::from_secs(5)) {
        Ok(())
    } else {
        Err(not(String::new()))
    }
}
fn buttons_stop(path: &str) -> Done {
    if buttons_run() {
        let _ = util::output_of(Command::new(path).arg("--quit"), Duration::from_secs(8));
    }
    if wait(|| !buttons_run(), Duration::from_secs(1)) {
        Ok(())
    } else {
        Err(failed("Không tắt được nút tròn", "The round buttons could not be switched off", ""))
    }
}
/// Round buttons over those of every window, now and after the next start.
pub fn set_buttons(on: bool) -> Done {
    let path = find("buttons.exe").ok_or_else(|| failed("Không thấy buttons.exe", "buttons.exe was not found", ""))?;
    util::reg_delete(HKEY_CURRENT_USER, APPROVED, buttons::RUN_NAME);
    if on {
        buttons_start(&path)?;
        util::reg_set_text(HKEY_CURRENT_USER, RUN, buttons::RUN_NAME, &format!("\"{path}\""))
            .map_err(|e| failed("Nút tròn sẽ không tự bật sau khi khởi động lại", "The round buttons will not come back after a restart", e.message()))
    } else {
        util::reg_delete(HKEY_CURRENT_USER, RUN, buttons::RUN_NAME);
        buttons_stop(&path)
    }
}
/// Forgets the programs that keep their own.
pub fn buttons_everywhere() -> Done {
    if let Some(Err(e)) = skip_file().map(std::fs::remove_file) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(failed("Không xóa được danh sách", "The list could not be deleted", e));
        }
    }
    match find("buttons.exe") {
        // It reads the list when it starts.
        Some(path) if buttons_run() => buttons_stop(&path).and_then(|()| buttons_start(&path)),
        _ => Ok(()),
    }
}

pub fn open(exe: &str) -> Done {
    let not = |why: String| failed("Không mở được", "It could not be opened", why);
    let path = find(exe).ok_or_else(|| not(exe.into()))?;
    Command::new(&path).spawn().map(drop).map_err(|e| not(e.to_string()))
}

/// Everything as it was before Tệp.
pub fn restore() -> Result<Vec<String>, Failed> {
    takeover::undo_all().map(|r| r.left).map_err(|e| failed("Không khôi phục được cách mở thư mục", "The way folders open could not be restored", e))
}
/// Makes Tệp the program that opens folders, or that Win+E opens, or puts back what was there. The keys that were left alone come back.
pub fn set_default(part: Part, on: bool) -> Result<Vec<String>, Failed> {
    if on {
        let path = find("files.exe").ok_or_else(|| failed("Không thấy files.exe", "files.exe was not found", ""))?;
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

#[cfg(test)]
mod tests {
    use super::*;
    /// Only on the build machine: it changes what starts with Windows.
    #[test]
    fn the_switch_writes_what_the_shell_reads() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            return;
        }
        let dir = local().unwrap().join(r"Programs\Barely");
        let exe = dir.join("barely.exe");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&exe, "not a program").unwrap();
        // An entry under the earlier name gives way.
        util::reg_set_text(HKEY_CURRENT_USER, RUN, "Smooth", r"C:\gone\smooth.exe").unwrap();
        assert!(set_autostart(true).is_ok() && autostarts());
        assert_eq!(util::reg_text(HKEY_CURRENT_USER, RUN, "Barely"), Some(format!("\"{}\"", exe.display())));
        assert_eq!(util::reg_text(HKEY_CURRENT_USER, RUN, "Smooth"), None);
        assert!(set_autostart(false).is_ok() && !autostarts());
        assert_eq!(util::reg_text(HKEY_CURRENT_USER, RUN, "Barely"), None);
        std::fs::remove_file(&exe).unwrap();
        let _ = std::fs::remove_dir(&dir);
        // Without a shell nothing is taken away.
        util::reg_set_text(HKEY_CURRENT_USER, RUN, "Smooth", r"C:\gone\smooth.exe").unwrap();
        assert!(set_autostart(true).is_err());
        assert!(util::reg_text(HKEY_CURRENT_USER, RUN, "Smooth").is_some());
        util::reg_delete(HKEY_CURRENT_USER, RUN, "Smooth");
    }
}
