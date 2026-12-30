//! Being the shell of this user instead of Explorer: the switch for it, the way back, and what a shell does after signing in.
//!
//! The switch is one value of this user alone. Without it Windows starts Explorer, as ever, so the way back is to delete it.
use crate::{one, util};
use smooth_core::startup;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Started with this, we are the shell.
pub const FLAG: &str = "--shell";
const WINLOGON: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
const SHELL: &str = "Shell";

/// This process is the shell now.
static ALONE: AtomicBool = AtomicBool::new(false);
pub fn begin() {
    ALONE.store(true, Relaxed);
}
/// Whether there is no Explorer to ask, because we are the shell.
pub fn alone() -> bool {
    ALONE.load(Relaxed)
}
/// In a test nothing of the user's is touched: no registry, no programs, no Explorer.
fn trying() -> bool {
    util::var("TEST").is_some()
}
/// Makes a window the one that programs and Windows take for the desktop. While there is one, a folder that is opened with
/// Explorer is only a folder, and does not turn into a second shell.
pub fn set_window(h: isize) -> bool {
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    type Set = unsafe extern "system" fn(HWND) -> BOOL;
    unsafe {
        let Ok(user) = GetModuleHandleW(w!("user32.dll")) else { return false };
        let Some(set) = GetProcAddress(user, s!("SetShellWindow")) else { return false };
        let set = std::mem::transmute::<unsafe extern "system" fn() -> isize, Set>(set);
        set(util::hwnd(h)).as_bool()
    }
}
/// Without a shell, minimised windows would lie along the edge of the screen as small title bars.
pub fn hide_minimised() {
    if trying() {
        return;
    }
    let mut m = MINIMIZEDMETRICS { cbSize: size_of::<MINIMIZEDMETRICS>() as u32, ..Default::default() };
    unsafe {
        if SystemParametersInfoW(SPI_GETMINIMIZEDMETRICS, m.cbSize, Some(&mut m as *mut _ as _), Default::default()).is_ok() {
            m.iArrange = MINIMIZEDMETRICS_ARRANGE(m.iArrange.0 | ARW_HIDE);
            let _ = SystemParametersInfoW(SPI_SETMINIMIZEDMETRICS, m.cbSize, Some(&mut m as *mut _ as _), Default::default());
        }
    }
}

/// The program that this user's entry starts, if there is one.
fn entry() -> Option<(PathBuf, String)> {
    let c = util::reg_text(HKEY_CURRENT_USER, WINLOGON, SHELL).filter(|c| !c.trim().is_empty())?;
    let (file, options) = startup::split(&c, |f| Path::new(f).is_file());
    Some((file.into(), options))
}
fn ours(e: &(PathBuf, String)) -> bool {
    // Its short name, too, which is all that may be left of the path when the program itself is gone.
    let name = e.0.file_name().unwrap_or_default().to_string_lossy().to_uppercase();
    e.1 == FLAG && (name.eq_ignore_ascii_case(one::EXE) || name.starts_with("WINDOW~") && name.ends_with(".EXE"))
}
/// Whether we are to be the shell from the next time this user signs in.
pub fn is_on() -> bool {
    entry().is_some_and(|e| ours(&e))
}
/// Nothing changes before the user signs in again. Refused if there is another shell already, or a policy that wants one.
pub fn turn_on(exe: &Path) -> Result<()> {
    let no = |why: &str| Err(Error::new(E_ACCESSDENIED, why));
    if trying() {
        return no("only a test");
    }
    if entry().is_some_and(|e| !ours(&e)) {
        return no("another shell is set for this user");
    }
    if util::reg_text(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Policies\System", SHELL).is_some() {
        return no("a policy sets the shell of this user");
    }
    // Windows takes several programs there, with commas between them.
    let path = util::short_path(exe);
    if !exe.is_file() || path.contains([',', '"']) {
        return no("this program cannot be started from there");
    }
    let _ = std::fs::remove_file(note());
    util::reg_set_text(HKEY_CURRENT_USER, WINLOGON, SHELL, &format!("\"{path}\" {FLAG}"))
}
/// Explorer again, from the next time on. An entry of somebody else stays.
pub fn turn_off() {
    if trying() {
        return;
    }
    if is_on() {
        util::reg_delete(HKEY_CURRENT_USER, WINLOGON, SHELL);
    }
    let _ = std::fs::remove_file(note());
}

/// The class of our own desktop.
pub const DESKTOP: PCWSTR = w!("WindowsShellDesktop");
/// Whether Explorer, or another program, is the shell now. A desktop of ours does not count: it may be the one that is just closing.
pub fn shell_runs() -> bool {
    let h = unsafe { GetShellWindow() };
    !h.is_invalid() && crate::wins::class(h) != unsafe { DESKTOP.to_string() }.unwrap_or_default()
}
/// Waits until nobody has the desktop, not even an earlier copy of ours.
pub fn wait_for_place(patience: Duration) {
    let since = Instant::now();
    while !unsafe { GetShellWindow() }.is_invalid() && since.elapsed() < patience {
        std::thread::sleep(Duration::from_millis(50));
    }
}
/// Explorer at once, and from now on. `true` when it is there. For when we cannot go on, so it does as little as possible.
pub fn give_back(patience: Duration) -> bool {
    if trying() {
        return false;
    }
    turn_off();
    let since = Instant::now();
    while !shell_runs() {
        // Again if it did not come: it may have found us still there. It becomes the shell only if there is none.
        if since.elapsed().as_secs().is_multiple_of(10) {
            let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
            let _ = std::process::Command::new(windows.join("explorer.exe")).current_dir(&windows).spawn();
            std::thread::sleep(Duration::from_secs(1));
        }
        if since.elapsed() > patience {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// When we were started as the shell lately.
fn note() -> PathBuf {
    util::data_dir().join("shell-starts.txt")
}
/// Before anything else as the shell: `false` if that has gone wrong too often just now. Then [`give_back`].
pub fn may_start() -> bool {
    let text = std::fs::read_to_string(note()).unwrap_or_default();
    let now = util::now();
    if startup::hopeless(&text, now) {
        return false;
    }
    let _ = std::fs::write(note(), startup::started(&text, now));
    true
}
/// After a minute or so in which all went well.
pub fn settled() {
    let _ = std::fs::remove_file(note());
}

/// Whether an installer of ours is at work: one with our program beside it. It may take its time between the old program and the new.
pub fn installing() -> bool {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut e).is_ok();
        let mut found = false;
        while more && !found {
            let ours = |p: String| Path::new(&p).parent().is_some_and(|d| [one::EXE, "WindowsShell.old.exe", "WindowsShell.new.exe"].iter().any(|f| d.join(f).is_file()));
            found = util::text(&e.szExeFile).eq_ignore_ascii_case("setup.exe") && util::process_path(e.th32ProcessID).is_some_and(ours);
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
        found
    }
}

/// The welcome screen goes when somebody says that there is something to see. Else it stays until Windows loses patience.
pub fn ready() {
    if trying() {
        return;
    }
    unsafe {
        for name in [w!("ShellDesktopSwitchEvent"), w!("Local\\ShellDesktopSwitchEvent"), w!("msgina: ShellReadyEvent")] {
            if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, name) {
                let _ = SetEvent(e);
                let _ = CloseHandle(e);
            }
        }
    }
}

/// `true` for the first one since this user signed in. The mark is the one Explorer leaves and looks for, so that whichever of us
/// comes second does not start everything again. It is gone when the user signs out.
pub fn first() -> bool {
    unsafe {
        let mut session = 0;
        if ProcessIdToSessionId(GetCurrentProcessId(), &mut session).is_err() {
            return false;
        }
        let path = HSTRING::from(format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo\{session}\StartupHasBeenRun"));
        let (mut k, mut how) = (HKEY::default(), REG_CREATE_KEY_DISPOSITION::default());
        let done = RegCreateKeyExW(HKEY_CURRENT_USER, &path, None, None, REG_OPTION_VOLATILE, KEY_WRITE, None, &mut k, Some(&mut how));
        if done.is_ok() {
            let _ = RegCloseKey(k);
        }
        done.is_ok() && how == REG_CREATED_NEW_KEY
    }
}

/// The texts under a key, by name. Places like `%ProgramFiles%` are filled in.
fn values(root: HKEY, path: &str) -> Vec<(String, String)> {
    let mut names = vec![];
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut k).is_ok() {
            // No value has a longer name.
            let mut b = vec![0u16; 16_384];
            let mut n = b.len() as u32;
            while RegEnumValueW(k, names.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_ok() {
                names.push(String::from_utf16_lossy(&b[..n as usize]));
                n = b.len() as u32;
            }
            let _ = RegCloseKey(k);
        }
    }
    names.into_iter().filter_map(|n| util::reg_text(root, path, &n).filter(|c| !c.trim().is_empty()).map(|c| (n, c))).collect()
}

/// What starts with Windows from the registry: where it stands, and where Task Manager keeps its word on it.
const RUNS: [(HKEY, &str, &str); 5] = [
    (HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion\Run", "Run"),
    (HKEY_LOCAL_MACHINE, r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run", "Run32"),
    (HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer\Run", ""),
    (HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer\Run", ""),
    (HKEY_CURRENT_USER, one::RUN_KEY, "Run"),
];
const ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
fn allowed(root: HKEY, kind: &str, name: &str) -> bool {
    kind.is_empty() || startup::allowed(util::reg_bytes(root, &format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\{kind}"), name).as_deref())
}

/// One thing to start.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Command(String),
    /// Out of a startup folder.
    File(PathBuf),
}
fn folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}
/// Everything that is to start when this user signs in, but for what runs only once. Entries of our own are left out: we run already.
pub fn programs() -> Vec<Item> {
    let me = std::env::current_exe().unwrap_or_default();
    let mine = |c: &str| {
        let file = startup::split(c, |f| Path::new(f).is_file()).0;
        file.eq_ignore_ascii_case(&me.to_string_lossy()) || Path::new(&file).file_name().is_some_and(|n| n.eq_ignore_ascii_case(one::EXE))
    };
    let mut out: Vec<Item> =
        RUNS.iter().flat_map(|(root, path, kind)| values(*root, path).into_iter().filter(|(name, c)| allowed(*root, kind, name) && !mine(c)).map(|(_, c)| Item::Command(c))).collect();
    for (root, id) in [(HKEY_LOCAL_MACHINE, &FOLDERID_CommonStartup), (HKEY_CURRENT_USER, &FOLDERID_Startup)] {
        let Some(list) = folder(id).and_then(|f| std::fs::read_dir(f).ok()) else { continue };
        let mut files: Vec<PathBuf> = list.flatten().map(|e| e.path()).collect();
        files.sort();
        for f in files {
            let name = f.file_name().unwrap_or_default().to_string_lossy();
            if !name.eq_ignore_ascii_case("desktop.ini") && allowed(root, "StartupFolder", &name) {
                out.push(Item::File(f));
            }
        }
    }
    out
}

/// Starts a command without asking anybody anything. One that needs an administrator is left out, as Explorer does it.
fn launch(command: &str) {
    let Ok(home) = std::env::var("USERPROFILE") else { return };
    unsafe {
        let mut line: Vec<u16> = command.encode_utf16().chain([0]).collect();
        let info = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut p = PROCESS_INFORMATION::default();
        let flags = CREATE_NEW_PROCESS_GROUP | CREATE_DEFAULT_ERROR_MODE;
        match CreateProcessW(None, Some(PWSTR(line.as_mut_ptr())), None, None, false, flags, None, &HSTRING::from(home), &info, &mut p) {
            Ok(()) => {
                let _ = CloseHandle(p.hThread);
                let _ = CloseHandle(p.hProcess);
            }
            Err(e) if e.code() == ERROR_ELEVATION_REQUIRED.to_hresult() => {}
            // Not a program itself, or one that only the shell knows where to find.
            Err(_) => {
                let (file, options) = startup::split(command, |f| Path::new(f).is_file());
                open(&file, &options);
            }
        }
    }
}
fn open(file: &str, options: &str) {
    let (file, options) = (HSTRING::from(file), HSTRING::from(options));
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(options.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    let _ = unsafe { ShellExecuteExW(&mut i) };
}

/// Starts what is to start with Windows, once after signing in. What is to run once for the whole computer is not ours to do: that
/// needs an administrator, and waits for the next time Explorer is the shell.
pub fn start_programs() {
    if trying() || !first() {
        return;
    }
    // One after the other, or all of them fight for the disk while the first windows are being drawn.
    const PAUSE: Duration = Duration::from_millis(200);
    for (name, command) in values(HKEY_CURRENT_USER, ONCE) {
        let after = startup::after(&name);
        if !after {
            util::reg_delete(HKEY_CURRENT_USER, ONCE, &name);
        }
        launch(&command);
        if after {
            util::reg_delete(HKEY_CURRENT_USER, ONCE, &name);
        }
        std::thread::sleep(PAUSE);
    }
    for p in programs() {
        match p {
            Item::Command(c) => launch(&c),
            Item::File(f) => open(&f.to_string_lossy(), ""),
        }
        std::thread::sleep(PAUSE);
    }
}
