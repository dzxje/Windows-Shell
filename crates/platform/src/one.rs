//! One program for everything: the taskbar's process also runs the round buttons, Files, Tasks and Settings, each on a thread
//! of its own. A second start hands what it was asked for to that process and ends.
use crate::util;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

/// The file of the program.
pub const EXE: &str = "WindowsShell.exe";
/// The class of the taskbar's window that hears the system. Its title is the folder with the settings.
pub const HOST: PCWSTR = w!("SmoothShellHost");
/// What starts with Windows, for this user.
pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Starts only the round buttons.
pub const BUTTONS: &str = "--buttons";
/// Keeps a window in the process that was started.
pub const APART: &str = "--apart";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Files,
    Tasks,
    Settings,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Files, Kind::Tasks, Kind::Settings];
    /// What it is started with.
    pub fn flag(self) -> &'static str {
        ["--files", "--tasks", "--settings"][self as usize]
    }
    pub fn of(flag: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.flag() == flag)
    }
    /// The number of its icon in the program. The first one is that of the program itself.
    pub fn icon(self) -> u16 {
        self as u16 + 2
    }
    /// What Windows tells its windows and shortcuts apart by, since they share one program.
    pub fn id(self) -> &'static str {
        ["WindowsShell.Files", "WindowsShell.Tasks", "WindowsShell.Settings"][self as usize]
    }
    pub fn class(self) -> PCWSTR {
        [w!("SmoothFiles"), w!("WindowsShellTasks"), w!("WindowsShellSettings")][self as usize]
    }
    pub fn name(self, vietnamese: bool) -> &'static str {
        let (vi, en) = [("Tệp", "Files"), ("Tác vụ", "Tasks"), ("Cài đặt", "Settings")][self as usize];
        if vietnamese {
            vi
        } else {
            en
        }
    }
}

/// Gives a window a place, an icon and a name of its own on taskbars.
pub fn mark(h: isize, kind: Kind, name: &str) {
    let Ok(exe) = std::env::current_exe() else { return };
    let exe = exe.to_string_lossy();
    let _ = unsafe { SHGetPropertyStoreForWindow::<IPropertyStore>(util::hwnd(h)) }.and_then(|s| {
        let set = |key, v: &str| unsafe { s.SetValue(key, &PROPVARIANT::from(v)) };
        // The rest counts only if it is there before the name of the program.
        set(&PKEY_AppUserModel_RelaunchCommand, &format!("\"{exe}\" {}", kind.flag()))?;
        set(&PKEY_AppUserModel_RelaunchDisplayNameResource, name)?;
        set(&PKEY_AppUserModel_RelaunchIconResource, &format!("{exe},-{}", kind.icon()))?;
        set(&PKEY_AppUserModel_ID, kind.id())
    });
}
/// Before the window is gone, or Windows keeps what [`mark`] said for as long as the process lives.
pub fn unmark(h: isize) {
    if let Ok(s) = unsafe { SHGetPropertyStoreForWindow::<IPropertyStore>(util::hwnd(h)) } {
        for key in [&PKEY_AppUserModel_ID, &PKEY_AppUserModel_RelaunchCommand, &PKEY_AppUserModel_RelaunchDisplayNameResource, &PKEY_AppUserModel_RelaunchIconResource] {
            let _ = unsafe { s.SetValue(key, &PROPVARIANT::default()) };
        }
    }
}

/// What a second start asks of the first.
#[derive(Serialize, Deserialize)]
struct Asked {
    args: Vec<String>,
    /// Where it was asked, for names of folders that begin there.
    dir: PathBuf,
}
/// Marks it among the messages with data.
pub const OPEN: usize = 0x5753_4f50;
const MOST: u32 = 128 * 1024;

fn host() -> Option<HWND> {
    unsafe { FindWindowW(HOST, &HSTRING::from(util::data_dir().as_os_str())) }.ok()
}

/// Asks the running taskbar to open a window. `false` if there is none, or an older one that cannot.
pub fn hand_over(args: &[String], dir: &Path) -> bool {
    let Some(h) = host() else { return false };
    let Ok(text) = serde_json::to_vec(&Asked { args: args.to_vec(), dir: dir.to_path_buf() }) else { return false };
    let d = COPYDATASTRUCT { dwData: OPEN, cbData: text.len() as u32, lpData: text.as_ptr() as _ };
    let mut answer = 0;
    unsafe {
        // We were started by the person in front of the screen; whoever opens the window may put it in front.
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        let sent = SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&d as *const _ as isize), SMTO_ABORTIFHUNG, 3000, Some(&mut answer));
        sent.0 != 0 && answer == 1
    }
}
/// For the window procedure of the taskbar: `true` if that was a request that is being done.
pub fn asked(d: &COPYDATASTRUCT) -> bool {
    if d.dwData != OPEN || d.lpData.is_null() || d.cbData > MOST {
        return false;
    }
    let bytes = unsafe { std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize) };
    serde_json::from_slice::<Asked>(bytes).is_ok_and(|a| open(a.args, a.dir))
}

type Opener = fn(Kind, &[String], &Path);
static OPENER: OnceLock<Opener> = OnceLock::new();
/// What opens a window on the calling thread and returns when it is closed.
pub fn opener(f: Opener) {
    let _ = OPENER.set(f);
}

/// How many threads of ours keep the process alive besides the taskbar.
static LIVE: Mutex<usize> = Mutex::new(0);
static FEWER: Condvar = Condvar::new();
fn live() -> MutexGuard<'static, usize> {
    LIVE.lock().unwrap_or_else(PoisonError::into_inner)
}
struct Living;
impl Living {
    fn new() -> Living {
        *live() += 1;
        Living
    }
}
impl Drop for Living {
    fn drop(&mut self) {
        *live() -= 1;
        FEWER.notify_all();
    }
}
/// Runs something that keeps the process alive on a thread of its own. If it panics, that is the end of it alone.
pub fn aside(name: &str, f: impl FnOnce() + Send + 'static) -> bool {
    let living = Living::new();
    let run = move || {
        let _living = living;
        let _ = std::panic::catch_unwind(AssertUnwindSafe(f));
    };
    std::thread::Builder::new().name(name.into()).spawn(run).is_ok()
}
thread_local!(static BROKE: Cell<bool> = const { Cell::new(false) });
/// For window procedures, which Windows calls: a panic must not go through it, or the whole process ends. It stops here, and the
/// thread is told to end its loop. `None` if that is what happened.
pub fn caught<T>(f: impl FnOnce() -> T) -> Option<T> {
    let done = std::panic::catch_unwind(AssertUnwindSafe(f)).ok();
    if done.is_none() {
        BROKE.set(true);
        unsafe { PostQuitMessage(1) };
    }
    done
}
/// Whether the loop of this thread ended because of that.
pub fn broke() -> bool {
    BROKE.get()
}

/// Waits until none is left, or for as long as that. `true` if there is none.
pub fn alone(time: Option<Duration>) -> bool {
    let since = Instant::now();
    let mut n = live();
    while *n > 0 {
        match time.map(|t| t.saturating_sub(since.elapsed())) {
            Some(Duration::ZERO) => return false,
            Some(left) => n = FEWER.wait_timeout(n, left).unwrap_or_else(PoisonError::into_inner).0,
            None => n = FEWER.wait(n).unwrap_or_else(PoisonError::into_inner),
        }
    }
    true
}

/// Opens a window in this process. `args` begin with the flag of a [`Kind`]; nothing else is done for anybody.
pub fn open(args: Vec<String>, dir: PathBuf) -> bool {
    let (Some(kind), Some(open)) = (args.first().and_then(|a| Kind::of(a)), OPENER.get()) else { return false };
    aside(kind.flag().trim_start_matches('-'), move || open(kind, &args[1..], &dir))
}

/// The windows of Files, Tasks and Settings in a process.
pub fn windows_of(pid: u32) -> Vec<isize> {
    let mut out = vec![];
    for k in Kind::ALL {
        let mut last = None;
        while let Ok(h) = unsafe { FindWindowExW(None, last, k.class(), None) } {
            if crate::wins::pid(h) == pid {
                out.push(util::id(h));
            }
            last = Some(h);
        }
    }
    out
}
/// Asks the windows here to close. One that is busy may stay.
pub fn close_all() {
    for h in windows_of(std::process::id()) {
        let _ = unsafe { PostMessageW(Some(util::hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}
/// Whether a window belongs to the taskbar itself rather than to one of the other threads of this process.
pub fn of_taskbar(h: HWND) -> bool {
    crate::wins::pid(h) == std::process::id() && matches!(crate::wins::class(h).as_str(), "SmoothShell" | "SmoothShellHost" | "Shell_TrayWnd" | "WindowsShellButtons" | "WindowsShellButtonsHost")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_panic_ends_only_its_own_thread() {
        assert!(aside("test", || panic!("on purpose")));
        assert!(alone(Some(Duration::from_secs(10))));
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        assert!(aside("test", move || drop(rx.recv())));
        assert!(!alone(Some(Duration::from_millis(30))));
        drop(tx);
        assert!(alone(Some(Duration::from_secs(10))));
    }
    #[test]
    fn only_windows_are_opened_for_others() {
        assert_eq!(Kind::ALL.map(|k| Kind::of(k.flag())), Kind::ALL.map(Some));
        assert!(!open(vec!["--quit".into()], PathBuf::new()));
        assert!(!open(vec![], PathBuf::new()));
        let text = br#"{"args":["--uninstall"],"dir":""}"#;
        assert!(!asked(&COPYDATASTRUCT { dwData: OPEN, cbData: text.len() as u32, lpData: text.as_ptr() as _ }));
    }
}
