//! Running processes, their resource use, and what kind each one is.
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tasks_core::model::{Id, Kind, Priority, Proc};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: i32, info: *mut c_void, len: u32, needed: *mut u32) -> i32;
    fn NtQueryInformationProcess(process: HANDLE, class: i32, info: *mut c_void, len: u32, needed: *mut u32) -> i32;
}

const SYSTEM_PROCESS_INFORMATION: i32 = 5;
const PROCESS_COMMAND_LINE_INFORMATION: i32 = 60;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004_u32 as i32;
const MIN_INTERVAL: Duration = Duration::from_millis(200);
const MAX_VERSION_READS: usize = 40;
const INITIAL_WORDS: usize = 64 * 1024;
const MAX_BYTES: usize = 256 * 1024 * 1024;

#[repr(C)]
#[allow(dead_code, non_snake_case)]
struct UnicodeString {
    Length: u16,
    MaximumLength: u16,
    Buffer: *mut u16,
}

#[repr(C)]
#[allow(dead_code, non_snake_case)]
struct SystemProcessInfo {
    NextEntryOffset: u32,
    NumberOfThreads: u32,
    WorkingSetPrivateSize: i64,
    HardFaultCount: u32,
    NumberOfThreadsHighWatermark: u32,
    CycleTime: u64,
    CreateTime: i64,
    UserTime: i64,
    KernelTime: i64,
    ImageName: UnicodeString,
    BasePriority: i32,
    UniqueProcessId: usize,
    InheritedFromUniqueProcessId: usize,
    HandleCount: u32,
    SessionId: u32,
    UniqueProcessKey: usize,
    PeakVirtualSize: usize,
    VirtualSize: usize,
    PageFaultCount: u32,
    PeakWorkingSetSize: usize,
    WorkingSetSize: usize,
    QuotaPeakPagedPoolUsage: usize,
    QuotaPagedPoolUsage: usize,
    QuotaPeakNonPagedPoolUsage: usize,
    QuotaNonPagedPoolUsage: usize,
    PagefileUsage: usize,
    PeakPagefileUsage: usize,
    PrivatePageCount: usize,
    ReadOperationCount: i64,
    WriteOperationCount: i64,
    OtherOperationCount: i64,
    ReadTransferCount: i64,
    WriteTransferCount: i64,
    OtherTransferCount: i64,
}

const _: () = {
    assert!(std::mem::offset_of!(SystemProcessInfo, UniqueProcessId) == 80);
    assert!(std::mem::offset_of!(SystemProcessInfo, WorkingSetSize) == 144);
};

/// One of these for every thread follows a process.
#[repr(C)]
#[allow(dead_code, non_snake_case)]
struct SystemThreadInfo {
    Times: [i64; 3],
    WaitTime: u32,
    StartAddress: usize,
    ClientId: [usize; 2],
    Priority: i32,
    BasePriority: i32,
    ContextSwitches: u32,
    ThreadState: u32,
    WaitReason: u32,
}
const _: () = assert!(size_of::<SystemThreadInfo>() == 80 && size_of::<SystemProcessInfo>() == 256);
/// `ThreadState` and `WaitReason` of one that was put to sleep.
const WAITING: u32 = 5;
const SUSPENDED: u32 = 5;

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct PrevRate {
    cpu_time: u64,
    io_bytes: u64,
    cpu: f32,
    disk: u64,
}

/// The user and the command line, as far as Windows tells.
type Details = (Option<Arc<str>>, Option<Arc<str>>);

struct Meta {
    path: String,
    critical: bool,
    can_open: bool,
    /// Whose it is and how it was started, once they were asked for.
    details: Option<Details>,
}

struct RawProc {
    id: Id,
    parent: u32,
    session: u32,
    name: String,
    cpu_time: u64,
    io_bytes: u64,
    memory: u64,
    threads: u32,
    suspended: bool,
    base: i32,
}

struct EnumCtx<'a> {
    frame_pids: &'a HashSet<u32>,
    app_pids: HashSet<u32>,
    hung_pids: HashSet<u32>,
}

pub struct Sampler {
    buf: Vec<u64>,
    path_buf: Vec<u16>,
    prev: HashMap<Id, PrevRate>,
    meta: HashMap<Id, Meta>,
    titles: HashMap<String, Option<String>>,
    /// Names by the numbers Windows has for accounts.
    users: HashMap<Vec<u8>, Option<Arc<str>>>,
    last_at: Option<Instant>,
    cpus: u32,
    session: Option<u32>,
    win_dir: String,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    pub fn new() -> Sampler {
        Sampler {
            buf: Vec::new(),
            path_buf: vec![0u16; 1024],
            prev: HashMap::new(),
            meta: HashMap::new(),
            titles: HashMap::new(),
            users: HashMap::new(),
            last_at: None,
            cpus: processor_count(),
            session: current_session(),
            win_dir: windows_dir(),
        }
    }

    /// With `details` also whose they are and how they were started.
    pub fn sample(&mut self, details: bool) -> Vec<Proc> {
        let Some(total_bytes) = self.query_processes() else { return Vec::new() };
        let now = Instant::now();
        let (elapsed, advance) = match self.last_at {
            Some(prev) => {
                let dt = now.saturating_duration_since(prev);
                if dt < MIN_INTERVAL {
                    (0.0, false)
                } else {
                    (dt.as_secs_f64(), true)
                }
            }
            None => (0.0, true),
        };

        let (raw, frame_pids) = parse_processes(&self.buf, total_bytes);
        let (app_pids, hung_pids) = visible_window_pids(&frame_pids);

        let mut next_prev = HashMap::with_capacity(raw.len());
        let mut next_meta = HashMap::with_capacity(raw.len());
        let mut out = Vec::with_capacity(raw.len());
        let mut budget = MAX_VERSION_READS;

        for r in raw {
            let (cpu, disk) = if advance {
                let rates = match (elapsed > 0.0, self.prev.get(&r.id)) {
                    (true, Some(old)) => {
                        let dcpu = r.cpu_time.saturating_sub(old.cpu_time) as f64;
                        let denom = elapsed * 10_000_000.0 * self.cpus as f64;
                        let cpu = (dcpu / denom * 100.0).clamp(0.0, 100.0) as f32;
                        let dio = r.io_bytes.saturating_sub(old.io_bytes) as f64;
                        (cpu, (dio / elapsed).max(0.0) as u64)
                    }
                    _ => (0.0, 0),
                };
                next_prev.insert(r.id, PrevRate { cpu_time: r.cpu_time, io_bytes: r.io_bytes, cpu: rates.0, disk: rates.1 });
                rates
            } else if let Some(old) = self.prev.get(&r.id) {
                next_prev.insert(r.id, *old);
                (old.cpu, old.disk)
            } else {
                next_prev.insert(r.id, PrevRate { cpu_time: r.cpu_time, io_bytes: r.io_bytes, cpu: 0.0, disk: 0 });
                (0.0, 0)
            };

            let (mut meta, efficient) = if r.id.pid == 4 {
                (Meta { path: String::new(), critical: true, can_open: false, details: None }, false)
            } else {
                let in_session = self.session == Some(r.session);
                if let Some(m) = self.meta.remove(&r.id) {
                    let efficient = m.can_open && in_session && open_limited(r.id.pid).is_some_and(|h| is_efficient(h.0));
                    (m, efficient)
                } else if let Some(h) = open_limited(r.id.pid) {
                    let path = read_path(h.0, &mut self.path_buf);
                    let critical = is_critical(h.0);
                    let efficient = in_session && is_efficient(h.0);
                    (Meta { path, critical, can_open: true, details: None }, efficient)
                } else {
                    (Meta { path: String::new(), critical: false, can_open: false, details: None }, false)
                }
            };

            if details && meta.can_open && meta.details.is_none() {
                meta.details = open_limited(r.id.pid).map(|h| (self.user_of(h.0), command_line(h.0)));
            }
            let (user, command) = meta.details.clone().filter(|_| details).unwrap_or_default();

            let name = if r.id.pid == 4 {
                "System".to_string()
            } else if r.name.is_empty() && !meta.path.is_empty() {
                meta.path.rsplit(['\\', '/']).next().unwrap_or(&meta.path).to_string()
            } else {
                r.name
            };

            let title = if r.id.pid == 4 {
                "System".to_string()
            } else if meta.path.is_empty() {
                strip_exe(&name)
            } else if let Some(cached) = self.titles.get(&meta.path) {
                cached.clone().unwrap_or_else(|| strip_exe(&name))
            } else if budget > 0 {
                budget -= 1;
                let desc = file_description(&meta.path);
                self.titles.insert(meta.path.clone(), desc.clone());
                desc.unwrap_or_else(|| strip_exe(&name))
            } else {
                strip_exe(&name)
            };

            let kind = if r.id.pid == 4 {
                Kind::Windows
            } else if app_pids.contains(&r.id.pid) {
                Kind::App
            } else if self.in_windows_dir(&meta.path) || meta.path.is_empty() {
                Kind::Windows
            } else {
                Kind::Background
            };

            out.push(Proc {
                id: r.id,
                parent: r.parent,
                name,
                title,
                path: meta.path.clone(),
                kind,
                cpu,
                memory: r.memory,
                disk,
                critical: meta.critical,
                efficient,
                gpu: 0.0,
                gpu_memory: 0,
                threads: r.threads,
                session: r.session,
                suspended: r.suspended,
                hung: hung_pids.contains(&r.id.pid),
                priority: Priority::of_base(r.base),
                time: r.cpu_time,
                io: r.io_bytes,
                user,
                command,
            });
            next_meta.insert(r.id, meta);
        }

        self.prev = next_prev;
        self.meta = next_meta;
        if advance {
            self.last_at = Some(now);
        }
        out
    }

    fn user_of(&mut self, process: HANDLE) -> Option<Arc<str>> {
        let mut raw = HANDLE::default();
        unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut raw) }.ok()?;
        let token = Handle(raw);
        // Room for the pointer and the longest number there is.
        let mut buf = [0u64; 16];
        let mut len = 0u32;
        unsafe { GetTokenInformation(token.0, TokenUser, Some(buf.as_mut_ptr().cast()), size_of_val(&buf) as u32, &mut len) }.ok()?;
        let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        let key = unsafe { std::slice::from_raw_parts(sid.0.cast::<u8>(), GetLengthSid(sid) as usize) }.to_vec();
        self.users.entry(key).or_insert_with(|| account(sid)).clone()
    }

    fn query_processes(&mut self) -> Option<usize> {
        if self.buf.is_empty() {
            self.buf.resize(INITIAL_WORDS, 0);
        }
        for _ in 0..16 {
            let len_bytes = (self.buf.len() * 8) as u32;
            let mut needed = 0u32;
            let status = unsafe { NtQuerySystemInformation(SYSTEM_PROCESS_INFORMATION, self.buf.as_mut_ptr().cast::<c_void>(), len_bytes, &mut needed) };
            if status == STATUS_INFO_LENGTH_MISMATCH {
                let cur = self.buf.len() * 8;
                // Add headroom so processes spawned before the retry fit too.
                let want = if needed as usize > cur { (needed as usize).saturating_add(64 * 1024) } else { cur.saturating_mul(2) };
                let words = want.min(MAX_BYTES).div_ceil(8);
                if words <= self.buf.len() {
                    return None;
                }
                self.buf.resize(words, 0);
                continue;
            }
            if status < 0 {
                return None;
            }
            let total = if needed > 0 && (needed as usize) <= self.buf.len() * 8 { needed as usize } else { self.buf.len() * 8 };
            return Some(total);
        }
        None
    }

    fn in_windows_dir(&self, path: &str) -> bool {
        if self.win_dir.is_empty() || path.is_empty() {
            return false;
        }
        if path.is_ascii() && self.win_dir.is_ascii() {
            let w = self.win_dir.as_bytes();
            path.len() >= w.len() && path.as_bytes()[..w.len()].eq_ignore_ascii_case(w)
        } else {
            path.to_lowercase().starts_with(&self.win_dir)
        }
    }
}

fn parse_processes(buf: &[u64], total: usize) -> (Vec<RawProc>, HashSet<u32>) {
    let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), buf.len() * 8) };
    let total = total.min(bytes.len());
    let entry_size = std::mem::size_of::<SystemProcessInfo>();
    let align_mask = std::mem::align_of::<SystemProcessInfo>() - 1;
    let mut out = Vec::with_capacity(256);
    let mut frame_pids = HashSet::new();
    let mut offset = 0usize;

    while offset.checked_add(entry_size).is_some_and(|end| end <= total) {
        if offset & align_mask != 0 {
            break;
        }
        let info = unsafe { &*bytes.as_ptr().add(offset).cast::<SystemProcessInfo>() };
        let pid = info.UniqueProcessId as u32;
        if pid != 0 {
            let name = read_unicode_string(&info.ImageName, bytes.as_ptr(), total);
            if name.eq_ignore_ascii_case("ApplicationFrameHost.exe") {
                frame_pids.insert(pid);
            }
            let cpu_time = (info.UserTime.max(0) as u64).saturating_add(info.KernelTime.max(0) as u64);
            let io_bytes = (info.ReadTransferCount.max(0) as u64).saturating_add(info.WriteTransferCount.max(0) as u64);
            out.push(RawProc {
                id: Id { pid, start: info.CreateTime.max(0) as u64 },
                parent: info.InheritedFromUniqueProcessId as u32,
                session: info.SessionId,
                name,
                cpu_time,
                io_bytes,
                memory: info.WorkingSetPrivateSize.max(0) as u64,
                threads: info.NumberOfThreads,
                suspended: asleep(bytes, offset + entry_size, info.NumberOfThreads as usize, total),
                base: info.BasePriority,
            });
        }
        if info.NextEntryOffset == 0 {
            break;
        }
        let Some(next) = offset.checked_add(info.NextEntryOffset as usize) else { break };
        if next <= offset {
            break;
        }
        offset = next;
    }

    (out, frame_pids)
}

/// Whether there are threads and all of them were put to sleep.
fn asleep(bytes: &[u8], at: usize, n: usize, total: usize) -> bool {
    let size = size_of::<SystemThreadInfo>();
    if n == 0 || n.checked_mul(size).and_then(|all| all.checked_add(at)).is_none_or(|end| end > total) {
        return false;
    }
    // The buffer is made of words and every size in it is one of whole words, so the place is a good one.
    let threads = unsafe { std::slice::from_raw_parts(bytes.as_ptr().add(at).cast::<SystemThreadInfo>(), n) };
    threads.iter().all(|t| t.ThreadState == WAITING && t.WaitReason == SUSPENDED)
}

fn account(sid: PSID) -> Option<Arc<str>> {
    let (mut name, mut domain) = ([0u16; 257], [0u16; 257]);
    let (mut n, mut d, mut kind) = (name.len() as u32, domain.len() as u32, SID_NAME_USE::default());
    unsafe { LookupAccountSidW(None, sid, Some(PWSTR(name.as_mut_ptr())), &mut n, Some(PWSTR(domain.as_mut_ptr())), &mut d, &mut kind) }.ok()?;
    Some(String::from_utf16_lossy(&name[..n as usize]).into())
}

fn command_line(process: HANDLE) -> Option<Arc<str>> {
    let mut needed = 0u32;
    unsafe { NtQueryInformationProcess(process, PROCESS_COMMAND_LINE_INFORMATION, std::ptr::null_mut(), 0, &mut needed) };
    if needed == 0 || needed as usize > 256 * 1024 {
        return None;
    }
    let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
    let bytes = buf.len() * 8;
    if unsafe { NtQueryInformationProcess(process, PROCESS_COMMAND_LINE_INFORMATION, buf.as_mut_ptr().cast(), bytes as u32, &mut needed) } < 0 {
        return None;
    }
    let s = read_unicode_string(unsafe { &*buf.as_ptr().cast::<UnicodeString>() }, buf.as_ptr().cast(), bytes);
    (!s.trim().is_empty()).then(|| s.trim().into())
}

fn read_unicode_string(us: &UnicodeString, base: *const u8, total: usize) -> String {
    if us.Buffer.is_null() || us.Length < 2 {
        return String::new();
    }
    let len_bytes = (us.Length & !1) as usize;
    let start = us.Buffer as usize;
    let Some(rel) = start.checked_sub(base as usize) else { return String::new() };
    if rel.checked_add(len_bytes).is_none_or(|end| end > total) || start & 1 != 0 {
        return String::new();
    }
    let wide = unsafe { std::slice::from_raw_parts(us.Buffer, len_bytes / 2) };
    String::from_utf16_lossy(wide).trim_end_matches('\0').to_string()
}

fn open_limited(pid: u32) -> Option<Handle> {
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok().map(Handle)
}

fn read_path(h: HANDLE, buf: &mut Vec<u16>) -> String {
    loop {
        let mut len = buf.len() as u32;
        if unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) }.is_ok() {
            return String::from_utf16_lossy(&buf[..len as usize]);
        }
        if unsafe { GetLastError() } == ERROR_INSUFFICIENT_BUFFER && buf.len() < 32768 {
            buf.resize(buf.len() * 2, 0);
            continue;
        }
        return String::new();
    }
}

fn is_critical(h: HANDLE) -> bool {
    let mut crit = BOOL(0);
    unsafe { IsProcessCritical(h, &mut crit) }.is_ok() && crit.as_bool()
}

fn is_efficient(h: HANDLE) -> bool {
    let mut state = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ..Default::default() };
    let size = std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32;
    let ok = unsafe { GetProcessInformation(h, ProcessPowerThrottling, (&mut state as *mut PROCESS_POWER_THROTTLING_STATE).cast::<c_void>(), size) }.is_ok();
    if !ok {
        return false;
    }
    let throttled = state.ControlMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0 && state.StateMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0;
    throttled && unsafe { GetPriorityClass(h) } == IDLE_PRIORITY_CLASS.0
}

fn file_description(path: &str) -> Option<String> {
    let p = HSTRING::from(path);
    let n = unsafe { GetFileVersionInfoSizeW(&p, None) };
    if n == 0 {
        return None;
    }
    let mut buf = vec![0u8; n as usize];
    unsafe { GetFileVersionInfoW(&p, None, n, buf.as_mut_ptr().cast::<c_void>()) }.ok()?;

    let (mut ptr, mut len) = (std::ptr::null_mut(), 0u32);
    if !unsafe { VerQueryValueW(buf.as_ptr().cast::<c_void>(), w!(r"\VarFileInfo\Translation"), &mut ptr, &mut len) }.as_bool() || ptr.is_null() || len < 4 {
        return None;
    }
    let trans = query_bytes(&buf, ptr, 4)?;
    let lang = u16::from_ne_bytes([trans[0], trans[1]]);
    let cp = u16::from_ne_bytes([trans[2], trans[3]]);

    let key = HSTRING::from(format!(r"\StringFileInfo\{lang:04x}{cp:04x}\FileDescription"));
    if !unsafe { VerQueryValueW(buf.as_ptr().cast::<c_void>(), &key, &mut ptr, &mut len) }.as_bool() || ptr.is_null() || len < 2 {
        return None;
    }
    let raw = query_bytes(&buf, ptr, (len as usize).saturating_mul(2))?;
    let wide: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|&c| u16::from_ne_bytes(c)).collect();
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    let text = String::from_utf16_lossy(&wide[..end]);
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn query_bytes(buf: &[u8], ptr: *const c_void, len: usize) -> Option<&[u8]> {
    let rel = (ptr as usize).checked_sub(buf.as_ptr() as usize)?;
    let end = rel.checked_add(len)?;
    buf.get(rel..end)
}

fn strip_exe(name: &str) -> String {
    let bytes = name.as_bytes();
    if bytes.len() >= 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".exe") {
        name[..bytes.len() - 4].to_string()
    } else {
        name.to_string()
    }
}

/// The processes with a window that can be seen, and those of them that do not answer.
fn visible_window_pids(frame_pids: &HashSet<u32>) -> (HashSet<u32>, HashSet<u32>) {
    unsafe extern "system" fn visit(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            if !IsWindowVisible(h).as_bool() {
                return true.into();
            }
            if GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
                return true.into();
            }
            let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
            if ex.contains(WS_EX_TOOLWINDOW) || GetWindowTextLengthW(h) <= 0 {
                return true.into();
            }
            let mut cloaked = 0u32;
            if DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast::<c_void>(), std::mem::size_of::<u32>() as u32).is_ok() && cloaked != 0 {
                return true.into();
            }
            let ctx = &mut *(l.0 as *mut EnumCtx<'_>);
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            // Store apps live inside a frame owned by ApplicationFrameHost.exe.
            if ctx.frame_pids.contains(&pid) {
                if let Ok(child) = FindWindowExW(Some(h), None, w!("Windows.UI.Core.CoreWindow"), None) {
                    if !child.is_invalid() {
                        let mut child_pid = 0u32;
                        GetWindowThreadProcessId(child, Some(&mut child_pid));
                        if child_pid != 0 {
                            pid = child_pid;
                        }
                    }
                }
            }
            if pid != 0 {
                ctx.app_pids.insert(pid);
                if IsHungAppWindow(h).as_bool() {
                    ctx.hung_pids.insert(pid);
                }
            }
            true.into()
        }
    }

    let mut ctx = EnumCtx { frame_pids, app_pids: HashSet::new(), hung_pids: HashSet::new() };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut ctx as *mut EnumCtx<'_> as isize));
    }
    (ctx.app_pids, ctx.hung_pids)
}

fn processor_count() -> u32 {
    let n = unsafe { GetActiveProcessorCount(0xFFFF) };
    if n > 0 {
        return n;
    }
    let mut info = SYSTEM_INFO::default();
    unsafe { GetSystemInfo(&mut info) };
    info.dwNumberOfProcessors.max(1)
}

fn current_session() -> Option<u32> {
    let mut session = 0u32;
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) }.is_ok().then_some(session)
}

fn windows_dir() -> String {
    let mut buf = [0u16; 260];
    let n = unsafe { GetWindowsDirectoryW(Some(&mut buf)) } as usize;
    let raw = if n == 0 {
        return String::new();
    } else if n < buf.len() {
        String::from_utf16_lossy(&buf[..n])
    } else {
        let mut big = vec![0u16; n];
        let m = unsafe { GetWindowsDirectoryW(Some(&mut big)) } as usize;
        if m == 0 || m > big.len() {
            return String::new();
        }
        String::from_utf16_lossy(&big[..m])
    };
    let mut s = raw.to_lowercase();
    if !s.is_empty() && !s.ends_with('\\') && !s.ends_with('/') {
        s.push('\\');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_this_process_and_what_it_does() {
        let mut s = Sampler::new();
        let me = |all: &[Proc]| all.iter().find(|p| p.id.pid == std::process::id()).cloned().unwrap();
        let first = me(&s.sample(false));
        assert_eq!((first.cpu, first.disk), (0.0, 0));
        let since = Instant::now();
        let mut n = 0u64;
        while since.elapsed() < Duration::from_millis(400) {
            n = std::hint::black_box(n + 1);
        }
        let all = s.sample(true);
        let second = me(&all);
        assert_eq!(first.id, second.id);
        assert!((first.user, first.command) == (None, None) && second.user.is_some_and(|u| !u.is_empty()) && second.command.is_some());
        assert!(second.threads > 0 && !second.suspended && !second.hung && second.time > first.time);
        assert!(second.cpu > 0.0 && second.cpu <= 100.0);
        assert!(second.memory > 0 && second.path.ends_with(".exe") && !second.critical);
        assert!(all.iter().all(|p| p.id.pid != 0));
        assert!(all.iter().any(|p| p.id.pid == 4 && p.critical));
    }
}
