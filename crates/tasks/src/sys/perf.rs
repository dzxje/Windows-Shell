//! System-wide processor, memory, disk, and network readings.
use std::collections::HashMap;
use std::ffi::c_void;
use std::time::{Duration, Instant};
use tasks_core::model::{Disk, Net, Reading};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::GetActiveProcessorCount;
use windows::Win32::System::IO::DeviceIoControl;

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: i32, info: *mut c_void, len: u32, needed: *mut u32) -> i32;
}

const SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION: i32 = 8;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004_u32 as i32;
const MIN_INTERVAL: Duration = Duration::from_millis(200);
const MAX_DRIVES: u32 = 16;
const RESCAN_EVERY: u32 = 30;
const IF_TYPE_ETHERNET: u32 = 6;
const IF_TYPE_WIFI: u32 = 71;

#[repr(C)]
#[derive(Clone, Copy, Default)]
#[allow(dead_code, non_snake_case)]
struct CpuPerfInfo {
    IdleTime: i64,
    KernelTime: i64,
    UserTime: i64,
    DpcTime: i64,
    InterruptTime: i64,
    InterruptCount: u32,
    Reserved: u32,
}

const _: () = assert!(std::mem::size_of::<CpuPerfInfo>() == 48);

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

struct MibTable(*mut MIB_IF_TABLE2);

impl Drop for MibTable {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { FreeMibTable(self.0.cast::<c_void>()) };
        }
    }
}

struct DriveState {
    index: u32,
    handle: Handle,
    prev: Option<(i64, i64, i64, i64)>,
    read: u64,
    write: u64,
    active: f32,
}

pub struct Perf {
    cpu_buf: Vec<CpuPerfInfo>,
    cpu_name: String,
    prev_cores: Vec<(i64, i64)>,
    last_cores: Vec<f32>,
    last_cpu: f32,
    drives: Vec<DriveState>,
    rescan_in: u32,
    prev_nets: HashMap<u64, (u64, u64)>,
    last_nets: Vec<Net>,
    last_at: Option<Instant>,
}

impl Default for Perf {
    fn default() -> Self {
        Self::new()
    }
}

impl Perf {
    pub fn new() -> Perf {
        let cpus = processor_count() as usize;
        Perf {
            cpu_buf: vec![CpuPerfInfo::default(); cpus.max(1)],
            cpu_name: read_cpu_name(),
            prev_cores: Vec::new(),
            last_cores: Vec::new(),
            last_cpu: 0.0,
            drives: Vec::new(),
            rescan_in: 0,
            prev_nets: HashMap::new(),
            last_nets: Vec::new(),
            last_at: None,
        }
    }

    pub fn sample(&mut self) -> Reading {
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

        if self.rescan_in == 0 {
            self.scan_drives();
            self.rescan_in = RESCAN_EVERY;
        }
        self.rescan_in = self.rescan_in.saturating_sub(1);

        let disks = if advance {
            self.sample_cores();
            self.sample_nets(elapsed);
            self.last_at = Some(now);
            self.sample_disks(elapsed)
        } else {
            self.drives.iter().map(|d| Disk { index: d.index, read: d.read, write: d.write, active: d.active }).collect()
        };
        let (cpu, cores, nets) = (self.last_cpu, self.last_cores.clone(), self.last_nets.clone());

        let (memory_used, memory_total) = memory_status();
        let (committed, commit_limit, cached, processes, threads, handles) = perf_info();
        let uptime = unsafe { GetTickCount64() } / 1000;

        Reading { cpu, cores, cpu_name: self.cpu_name.clone(), memory_used, memory_total, committed, commit_limit, cached, processes, threads, handles, uptime, disks, nets, gpus: vec![] }
    }

    fn sample_cores(&mut self) {
        let entry_size = std::mem::size_of::<CpuPerfInfo>();
        let mut count = 0usize;
        for _ in 0..8 {
            let len = (self.cpu_buf.len() * entry_size) as u32;
            let mut needed = 0u32;
            let status = unsafe { NtQuerySystemInformation(SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION, self.cpu_buf.as_mut_ptr().cast::<c_void>(), len, &mut needed) };
            if status == STATUS_INFO_LENGTH_MISMATCH {
                let want = (needed as usize).div_ceil(entry_size).max(self.cpu_buf.len().saturating_mul(2));
                if want <= self.cpu_buf.len() || want > 4096 {
                    return;
                }
                self.cpu_buf.resize(want, CpuPerfInfo::default());
                continue;
            }
            if status < 0 {
                return;
            }
            count = ((needed as usize) / entry_size).min(self.cpu_buf.len());
            break;
        }
        if count == 0 {
            return;
        }

        let mut next_prev = Vec::with_capacity(count);
        let mut cores = Vec::with_capacity(count);
        let same_count = self.prev_cores.len() == count;
        for (i, entry) in self.cpu_buf[..count].iter().enumerate() {
            let idle = entry.IdleTime;
            // KernelTime already includes IdleTime.
            let total = entry.KernelTime.saturating_add(entry.UserTime);
            let usage = match self.prev_cores.get(i).filter(|_| same_count) {
                Some(&(pi, pt)) => {
                    let di = idle.saturating_sub(pi);
                    let dt = total.saturating_sub(pt);
                    if dt <= 0 {
                        0.0
                    } else {
                        (100.0 - (di as f64 / dt as f64) * 100.0).clamp(0.0, 100.0) as f32
                    }
                }
                None => 0.0,
            };
            next_prev.push((idle, total));
            cores.push(usage);
        }

        self.prev_cores = next_prev;
        self.last_cpu = cores.iter().sum::<f32>() / cores.len() as f32;
        self.last_cores = cores;
    }

    fn scan_drives(&mut self) {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let mut added = false;
        for index in 0..MAX_DRIVES {
            if self.drives.iter().any(|d| d.index == index) {
                continue;
            }
            let path = HSTRING::from(format!(r"\\.\PhysicalDrive{index}"));
            let Ok(h) = (unsafe { CreateFileW(&path, 0, share, None, OPEN_EXISTING, Default::default(), None) }) else { continue };
            self.drives.push(DriveState { index, handle: Handle(h), prev: None, read: 0, write: 0, active: 0.0 });
            added = true;
        }
        if added {
            self.drives.sort_by_key(|d| d.index);
        }
    }

    fn sample_disks(&mut self, elapsed: f64) -> Vec<Disk> {
        let mut out = Vec::with_capacity(self.drives.len());
        self.drives.retain_mut(|d| {
            let mut dp = DISK_PERFORMANCE::default();
            let mut bytes = 0u32;
            let dp_ptr = (&mut dp as *mut DISK_PERFORMANCE).cast::<c_void>();
            let dp_size = std::mem::size_of::<DISK_PERFORMANCE>() as u32;
            let ok = unsafe { DeviceIoControl(d.handle.0, IOCTL_DISK_PERFORMANCE, None, 0, Some(dp_ptr), dp_size, Some(&mut bytes), None) }.is_ok();
            if !ok {
                return false;
            }
            if elapsed > 0.0 {
                if let Some((r0, w0, i0, q0)) = d.prev {
                    d.read = if dp.BytesRead >= r0 { ((dp.BytesRead - r0) as f64 / elapsed) as u64 } else { 0 };
                    d.write = if dp.BytesWritten >= w0 { ((dp.BytesWritten - w0) as f64 / elapsed) as u64 } else { 0 };
                    let di = dp.IdleTime.saturating_sub(i0);
                    let dq = dp.QueryTime.saturating_sub(q0);
                    d.active = if dq <= 0 { 0.0 } else { (100.0 - (di as f64 / dq as f64) * 100.0).clamp(0.0, 100.0) as f32 };
                }
            }
            d.prev = Some((dp.BytesRead, dp.BytesWritten, dp.IdleTime, dp.QueryTime));
            out.push(Disk { index: d.index, read: d.read, write: d.write, active: d.active });
            true
        });
        out
    }

    fn sample_nets(&mut self, elapsed: f64) {
        let mut raw: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if unsafe { GetIfTable2(&mut raw) }.is_err() || raw.is_null() {
            self.last_nets.clear();
            self.prev_nets.clear();
            return;
        }
        let table = MibTable(raw);
        let count = unsafe { (*table.0).NumEntries } as usize;
        let mut next_prev = HashMap::new();
        let mut out = Vec::new();

        if count > 0 {
            let rows = unsafe { std::slice::from_raw_parts((*table.0).Table.as_ptr(), count) };
            for row in rows {
                let is_hw = row.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
                if !is_hw || row.OperStatus != IfOperStatusUp || !matches!(row.Type, IF_TYPE_ETHERNET | IF_TYPE_WIFI) {
                    continue;
                }
                let luid = unsafe { row.InterfaceLuid.Value };
                let (rx, tx) = (row.InOctets, row.OutOctets);
                let (down, up) = match (elapsed > 0.0, self.prev_nets.get(&luid)) {
                    (true, Some(&(r0, t0))) => (if rx >= r0 { ((rx - r0) as f64 / elapsed) as u64 } else { 0 }, if tx >= t0 { ((tx - t0) as f64 / elapsed) as u64 } else { 0 }),
                    _ => (0, 0),
                };
                next_prev.insert(luid, (rx, tx));
                let end = row.Alias.iter().position(|&c| c == 0).unwrap_or(row.Alias.len());
                out.push(Net { name: String::from_utf16_lossy(&row.Alias[..end]), down, up });
            }
        }

        self.prev_nets = next_prev;
        self.last_nets = out;
    }
}

fn memory_status() -> (u64, u64) {
    let mut mem = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut mem) }.is_ok() {
        (mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys), mem.ullTotalPhys)
    } else {
        (0, 0)
    }
}

fn perf_info() -> (u64, u64, u64, u32, u32, u32) {
    let mut pi = PERFORMANCE_INFORMATION { cb: std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32, ..Default::default() };
    if unsafe { GetPerformanceInfo(&mut pi, pi.cb) }.is_err() {
        return (0, 0, 0, 0, 0, 0);
    }
    let page = pi.PageSize as u64;
    ((pi.CommitTotal as u64).saturating_mul(page), (pi.CommitLimit as u64).saturating_mul(page), (pi.SystemCache as u64).saturating_mul(page), pi.ProcessCount, pi.ThreadCount, pi.HandleCount)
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

fn read_cpu_name() -> String {
    let (path, name) = (w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"), w!("ProcessorNameString"));
    let mut size = 0u32;
    if unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, path, name, RRF_RT_REG_SZ, None, None, Some(&mut size)) }.is_err() || size == 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    if unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, path, name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast::<c_void>()), Some(&mut size)) }.is_err() {
        return String::new();
    }
    let chars = ((size as usize) / 2).min(buf.len());
    let end = buf[..chars].iter().position(|&c| c == 0).unwrap_or(chars);
    String::from_utf16_lossy(&buf[..end]).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_possible() {
        let mut p = Perf::new();
        p.sample();
        std::thread::sleep(Duration::from_millis(250));
        let r = p.sample();
        assert!((0.0..=100.0).contains(&r.cpu) && !r.cores.is_empty());
        assert!(r.memory_used > 0 && r.memory_used < r.memory_total);
        assert!(r.committed <= r.commit_limit && r.processes > 1 && r.threads > r.processes);
        assert!(r.disks.iter().all(|d| (0.0..=100.0).contains(&d.active)));
    }
}
