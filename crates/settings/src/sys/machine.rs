//! What the computer is.
use settings::facts::{windows_name, Machine};
use smooth_platform::util;
use windows::core::HSTRING;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

pub fn read() -> Machine {
    const CURRENT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let text = |key: &str, name: &str| util::reg_text(HKEY_LOCAL_MACHINE, key, name).unwrap_or_default().trim().to_string();
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let (mut free, mut total) = (0u64, 0u64);
    if unsafe { GetDiskFreeSpaceExW(&HSTRING::from(format!(r"{drive}\")), Some(&mut free), Some(&mut total), None) }.is_err() {
        (free, total) = (0, 0);
    }
    let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let memory = unsafe { GlobalMemoryStatusEx(&mut memory) }.map_or(0, |()| memory.ullTotalPhys);
    Machine {
        name: std::env::var("COMPUTERNAME").unwrap_or_default(),
        windows: windows_name(&text(CURRENT, "ProductName"), &text(CURRENT, "DisplayVersion"), &text(CURRENT, "CurrentBuildNumber"), util::reg_u32(HKEY_LOCAL_MACHINE, CURRENT, "UBR")),
        processor: text(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString"),
        memory,
        drive,
        disk_free: free,
        disk_total: total,
    }
}
