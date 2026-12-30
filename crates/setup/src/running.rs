//! Our programs that are running, found by where their file is, and asked to close. Nothing is ever killed.
use setup::{inside, QUIET};
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::{BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Debug)]
pub struct Process {
    pub pid: u32,
    pub path: String,
}
impl Process {
    pub fn name(&self) -> String {
        self.path.rsplit('\\').next().unwrap_or_default().to_lowercase()
    }
}

fn image(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = (vec![0u16; 32768], 32768);
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// Every process of this user whose program can be told, but this one.
pub fn all() -> Vec<Process> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut e).is_ok();
        while more {
            if e.th32ProcessID != std::process::id() {
                if let Some(path) = image(e.th32ProcessID) {
                    out.push(Process { pid: e.th32ProcessID, path });
                }
            }
            more = Process32NextW(snapshot, &mut e).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    out
}

/// The program that has a window of this class, if it runs.
pub fn host(class: &str) -> Option<Process> {
    unsafe {
        let window = FindWindowW(&HSTRING::from(class), None).ok()?;
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        image(pid).map(|path| Process { pid, path })
    }
}

pub fn within(folder: &Path) -> Vec<Process> {
    let folder = folder.to_string_lossy();
    all().into_iter().filter(|p| inside(&p.path, &folder)).collect()
}

unsafe extern "system" fn close_window(window: HWND, pid: LPARAM) -> BOOL {
    let mut owner = 0;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut owner));
        if owner == pid.0 as u32 && IsWindowVisible(window).as_bool() {
            let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    true.into()
}

fn wait(mut until: impl FnMut() -> bool, patience: Duration) {
    let end = Instant::now() + patience;
    while !until() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Starts a program and waits for it, but not for ever. Whether it ended and was content.
pub fn ask(program: &Path, options: &[&str], patience: Duration) -> bool {
    let Ok(mut p) = std::process::Command::new(program).args(options).current_dir(std::env::temp_dir()).spawn() else { return false };
    let mut content = None;
    wait(
        || {
            content = p.try_wait().ok().flatten().map(|s| s.success());
            content.is_some()
        },
        patience,
    );
    content == Some(true)
}
/// Starts a program that is to stay, and waits for its window of this class. That it runs says little: it may be showing what went wrong.
pub fn comes(program: &Path, options: &[&str], class: &str) -> bool {
    let Ok(mut p) = std::process::Command::new(program).args(options).current_dir(std::env::temp_dir()).spawn() else { return false };
    let pid = p.id();
    let (mut there, mut ended) = (false, false);
    wait(
        || {
            there = host(class).is_some_and(|h| h.pid == pid);
            ended = !matches!(p.try_wait(), Ok(None));
            there || ended
        },
        Duration::from_secs(20),
    );
    // And a moment later still.
    if there {
        std::thread::sleep(Duration::from_secs(1));
        there = matches!(p.try_wait(), Ok(None));
    }
    there
}

/// Asks those of `names` that run from the folder to close, waits a little, and says which are still there.
pub fn close(folder: &Path, names: &[String]) -> Vec<Process> {
    let names: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let ours = || within(folder).into_iter().filter(|p| names.contains(&p.name())).collect::<Vec<_>>();
    let found = ours();
    // The shell has its own way to leave, which gives the taskbar back, and the round buttons have one too.
    for one in QUIET.iter().filter_map(|n| found.iter().find(|p| p.name() == *n)) {
        ask(Path::new(&one.path), &["--quit"], Duration::from_secs(15));
    }
    for p in found.iter().filter(|p| !QUIET.contains(&p.name().as_str())) {
        unsafe {
            let _ = EnumWindows(Some(close_window), LPARAM(p.pid as isize));
        }
    }
    wait(|| ours().is_empty(), Duration::from_secs(8));
    ours()
}
