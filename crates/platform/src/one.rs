//! One program for everything: the taskbar's process also runs the round buttons, Files, Tasks and Settings, each on a thread
//! of its own. A second start hands what it was asked for to that process and ends.
use crate::image::Pixels;
use crate::util;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

/// The file of the program.
pub const EXE: &str = "WindowsShell.exe";
/// The class of the taskbar's window that hears the system. Its title is the folder with the settings.
pub const HOST: PCWSTR = w!("SmoothShellHost");
/// What starts with Windows, for this user.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Task Manager's switch for it.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// Our entry there, and those from when the taskbar and the buttons were programs of their own.
pub const RUN: &str = "Windows Shell";
const RUN_BEFORE: [&str; 3] = [smooth_core::BEFORE, smooth_core::WAS, "Windows Shell Buttons"];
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
    pub fn of_id(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id().eq_ignore_ascii_case(id))
    }
    /// Its icon out of this program. Slow enough for a worker thread.
    pub fn picture(self, size: i32) -> Option<Pixels> {
        unsafe {
            let module = GetModuleHandleW(None).ok()?;
            let icon = LoadImageW(Some(module.into()), PCWSTR(std::ptr::without_provenance(self.icon().into())), IMAGE_ICON, size, size, Default::default()).ok()?;
            let icon = HICON(icon.0);
            let p = crate::image::from_hicon(icon);
            let _ = DestroyIcon(icon);
            p
        }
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

/// Whether the taskbar starts with Windows. An entry that Task Manager has switched off does not count.
pub fn starts() -> bool {
    [RUN, RUN_BEFORE[0], RUN_BEFORE[1]].iter().any(|name| {
        let off = util::reg_bytes(HKEY_CURRENT_USER, APPROVED, name).is_some_and(|b| b.first().is_some_and(|b| b & 1 != 0));
        !off && util::reg_text(HKEY_CURRENT_USER, RUN_KEY, name).is_some_and(|c| !c.trim_end().ends_with(BUTTONS))
    })
}
/// One entry for whatever is to start: the taskbar, which brings the round buttons along, or they alone.
pub fn set_starts(bar: bool, buttons: bool) -> Result<()> {
    let exe = std::env::current_exe().map_err(|e| Error::new(E_FAIL, e.to_string()))?;
    for name in [RUN].iter().chain(&RUN_BEFORE) {
        util::reg_delete(HKEY_CURRENT_USER, APPROVED, name);
        util::reg_delete(HKEY_CURRENT_USER, RUN_KEY, name);
    }
    let options = match (bar, buttons) {
        (true, _) => String::new(),
        (false, true) => format!(" {BUTTONS}"),
        (false, false) => return Ok(()),
    };
    util::reg_set_text(HKEY_CURRENT_USER, RUN_KEY, RUN, &format!("\"{}\"{options}", exe.display()))
}

/// What the running taskbar can be asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// Its settings.
    Show = 1,
    /// End the whole program.
    Quit = 2,
    /// End only the taskbar; the windows stay.
    Leave = 3,
    /// Start the round buttons there.
    Buttons = 4,
    /// Be the shell no longer, and bring Explorer back.
    Explorer = 5,
}
/// Copies up to 0.6.0-vi.6 and this one talk to each other by the names of this message and of the host, so they stay as they were.
pub fn call_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("SmoothShellCall")) }
}
/// Sends it, and says which process has it.
pub fn call(c: Call) -> Option<u32> {
    unsafe {
        let h = host()?;
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        PostMessageW(Some(h), call_message(), WPARAM(c as usize), LPARAM(0)).ok().map(|_| crate::wins::pid(h))
    }
}
/// Whether a taskbar runs and has come far enough to be spoken to.
pub fn there() -> bool {
    host().is_some()
}

/// Whether the taskbar is there and answers within that time.
pub fn answers(time: Duration) -> bool {
    host().is_some_and(|h| unsafe { SendMessageTimeoutW(h, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, time.as_millis() as u32, None) }.0 != 0)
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
/// While `BARELY_TEST` is set, a window that gets this message breaks down.
pub const BREAK: u32 = WM_APP + 0x99;
/// For window procedures, which Windows calls: a panic must not go through it, or the whole process ends. It stops here, and the
/// thread is told to end its loop. `None` if that is what happened.
pub fn caught<T>(message: u32, f: impl FnOnce() -> T) -> Option<T> {
    let run = || {
        assert!(message != BREAK || util::var("TEST").is_none(), "asked for by a test");
        f()
    };
    let done = std::panic::catch_unwind(AssertUnwindSafe(run)).ok();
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
/// The same, once: the thread is about to begin again.
pub fn mended() -> bool {
    BROKE.replace(false)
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
    if ENDING.load(Relaxed) {
        return false;
    }
    aside(kind.flag().trim_start_matches('-'), move || open(kind, &args[1..], &dir))
}

/// The same for a part of this program: in the taskbar's process if there is one, else here.
pub fn start(kind: Kind, args: &[&str]) -> bool {
    let whole: Vec<String> = [kind.flag()].iter().chain(args).map(|a| a.to_string()).collect();
    let dir = std::env::current_dir().unwrap_or_default();
    host().is_some_and(|h| crate::wins::pid(h) != std::process::id()) && hand_over(&whole, &dir) || open(whole, dir)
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
/// The process is to end: nothing new is opened in it.
static ENDING: AtomicBool = AtomicBool::new(false);
/// Asks the windows here to close, also one that is only just coming, and returns when the last is gone. One that is busy stays
/// until it is closed by hand. `also` is done with every look, for what has no window of its own to close.
pub fn close_all(also: impl Fn()) {
    ENDING.store(true, Relaxed);
    let mut asked = vec![];
    loop {
        also();
        for h in windows_of(std::process::id()) {
            if !asked.contains(&h) {
                asked.push(h);
                let _ = unsafe { PostMessageW(Some(util::hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
        }
        if alone(Some(Duration::from_millis(300))) {
            return;
        }
    }
}
/// Whether a window belongs to the taskbar itself rather than to one of the other threads of this process.
pub fn of_taskbar(h: HWND) -> bool {
    crate::wins::pid(h) == std::process::id()
        && matches!(crate::wins::class(h).as_str(), "SmoothShell" | "SmoothShellHost" | "Shell_TrayWnd" | "WindowsShellButtons" | "WindowsShellButtonsHost" | "WindowsShellDesktop")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_panic_ends_only_its_own_thread() {
        assert!(aside("test", || panic!("on purpose")));
        assert!(alone(Some(Duration::from_secs(10))));
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        assert!(aside("test", move || rx.recv().unwrap_or_default()));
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
