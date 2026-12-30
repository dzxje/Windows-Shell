//! A second, tiny process that waits for the first one to end. However that happens, the
//! Windows taskbar comes back.
use smooth_platform::{one, own, taskbar, util};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Duration;
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};

/// What a program that has panicked ends with.
pub const PANIC: u32 = 101;

/// Wait for the taskbar of this data folder to be gone, whatever else its process still does.
pub fn left(time: Duration) -> bool {
    let since = std::time::Instant::now();
    while running() {
        if since.elapsed() > time {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

fn spawn(how: &str, pid: u32, shell: bool) {
    if let Ok(exe) = std::env::current_exe() {
        // Its own process group, so closing a console does not take it along.
        let _ = Command::new(exe).args([how, &pid.to_string()]).args(shell.then_some(own::FLAG)).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn();
    }
}
pub fn start(shell: bool) {
    spawn("--guard", std::process::id(), shell);
}
/// The guard is started by a process that ends at once. That way it belongs to nobody, and
/// "End process tree" in Task Manager does not reach it.
pub fn detach(pid: u32, shell: bool) {
    spawn("--watch", pid, shell);
}

/// The guard itself. `shell`: there is no Explorer, so what comes back is we ourselves, or Explorer if that does not work.
pub fn watch(pid: u32, shell: bool) {
    if shell {
        return watch_shell(pid);
    }
    let code = unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return taskbar::restore();
        };
        // Holds almost nothing in memory while it waits.
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        let started = util::now();
        // The taskbar may leave while windows keep the process, and it is the taskbar that counts here.
        if let Ok(m) = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name()) {
            WaitForMultipleObjects(&[p, m], false, INFINITE);
            // Let go at once: while anybody holds it, it looks as if there was a taskbar.
            let _ = CloseHandle(m);
            // One that breaks down gives the mutex back a moment before the process is gone.
            WaitForSingleObject(p, 1500);
        } else {
            WaitForSingleObject(p, INFINITE);
        }
        let mut code = 0;
        let _ = GetExitCodeProcess(p, &mut code);
        let _ = CloseHandle(p);
        (code, util::now() - started)
    };
    // The next copy may be there already. It looks after the taskbar itself.
    if !running() {
        taskbar::restore();
    }
    let second = Duration::from_secs(1);
    std::thread::sleep(second * 2);
    taskbar::settle();
    // Come back after a crash, but not in circles, and not when somebody ended it on purpose.
    let (code, lived) = code;
    if (code == PANIC || code >= 0xC000_0000) && lived > 60 {
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe).spawn();
        }
        return;
    }
    // Explorer itself may be down, or just starting. Wait until there is a taskbar to give back,
    // unless another copy has taken over.
    for _ in 0..600 {
        if !taskbar::hidden() || running() {
            break;
        }
        std::thread::sleep(second);
        taskbar::restore();
        if !taskbar::hidden() {
            std::thread::sleep(second * 2);
            taskbar::settle();
        }
    }
}

/// How long the taskbar may not answer before it is ended.
const HANGS: Duration = Duration::from_secs(60);
fn watch_shell(pid: u32) {
    let look = Duration::from_secs(10);
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) else { return again() };
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        let mut heard = std::time::Instant::now();
        while WaitForSingleObject(p, look.as_millis() as u32) == WAIT_TIMEOUT {
            if !running() {
                // Only the taskbar is gone, or somebody else has it.
                break;
            }
            if one::answers(Duration::from_secs(5)) {
                heard = std::time::Instant::now();
            } else if heard.elapsed() >= HANGS {
                let _ = TerminateProcess(p, PANIC);
                WaitForSingleObject(p, 5000);
                // The second time in a while there is no hope that a third would be better.
                let note = util::data_dir().join("shell-hung.txt");
                let last = std::fs::read_to_string(&note).ok().and_then(|t| t.trim().parse::<i64>().ok());
                let _ = std::fs::write(note, util::now().to_string());
                if last.is_some_and(|t| (0..30 * 60).contains(&(util::now() - t))) {
                    own::give_back(Duration::from_secs(30));
                    return;
                }
                break;
            }
        }
        let _ = CloseHandle(p);
    }
    again();
}
/// Somebody has to be the shell. The next one may be on its way, after an update for example.
fn again() {
    let began = std::time::Instant::now();
    let mut since = began;
    while since.elapsed() < Duration::from_secs(if util::var("TEST").is_some() { 3 } else { 10 }) {
        // It brings the next one itself, or the old one back.
        if began.elapsed() < Duration::from_secs(5 * 60) && own::installing() {
            since = std::time::Instant::now();
        }
        // The user is signing out.
        if unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0 || running() || own::shell_runs() {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    // Explorer was wanted back.
    if util::var("TEST").is_none() && !own::is_on() {
        own::give_back(Duration::from_secs(30));
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        if Command::new(exe).arg(own::FLAG).spawn().is_ok() {
            return;
        }
    }
    own::give_back(Duration::from_secs(30));
}

/// Each data folder has its own instance. The guard of a copy up to 0.6.0-vi.6 looks for the next one by this name, so it stays as it was.
fn name() -> HSTRING {
    let id = util::data_dir().to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    HSTRING::from(format!("Local\\SmoothShell-{id:016x}"))
}
fn running() -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name()).map(|m| CloseHandle(m)).is_ok() }
}
/// Says that this process has the taskbar of its data folder, until it is dropped.
pub struct Alone(HANDLE);
impl Drop for Alone {
    /// On the thread that made it, or the guard does not hear of it.
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}
/// `None` when another instance uses this data folder.
pub fn alone() -> Option<Alone> {
    unsafe {
        let Ok(m) = CreateMutexW(None, true, &name()) else { return None };
        let there = GetLastError() == ERROR_ALREADY_EXISTS;
        // Not kept if it belongs to somebody else: it would outlive them.
        let m = Alone(m);
        (!there).then_some(m)
    }
}
/// Wait for a process to end, but not for longer than that.
pub fn ended(pid: u32, time: Duration) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return true };
        let gone = WaitForSingleObject(p, time.as_millis() as u32) == WAIT_OBJECT_0;
        let _ = CloseHandle(p);
        gone
    }
}
