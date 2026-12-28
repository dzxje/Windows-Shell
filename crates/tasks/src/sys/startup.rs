//! Lists Windows startup entries and toggles them through StartupApproved.
use std::path::{Path, PathBuf};
use tasks_core::model::{Fail, Source, Startup};
use windows::core::{w, Interface, GUID, HSTRING, PWSTR};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_MORE_DATA, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegEnumValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    REG_BINARY, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS, REG_SZ, RRF_RT_REG_BINARY,
};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::UI::Shell::{FOLDERID_CommonStartup, FOLDERID_Startup, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT, SLGP_RAWPATH};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

struct RegKey(HKEY);

impl Drop for RegKey {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

fn approved_where(source: Source) -> (HKEY, &'static str) {
    match source {
        Source::UserRun => (HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"),
        Source::MachineRun => (HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"),
        Source::MachineRun32 => (HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32"),
        Source::UserFolder => (HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder"),
        Source::CommonFolder => (HKEY_LOCAL_MACHINE, r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder"),
    }
}

fn win32_fail(err: WIN32_ERROR) -> Fail {
    if err == ERROR_ACCESS_DENIED {
        Fail::Denied
    } else {
        Fail::Other(err.to_hresult().0)
    }
}

fn open_key(root: HKEY, path: &str, access: REG_SAM_FLAGS) -> Result<RegKey, WIN32_ERROR> {
    let mut raw = HKEY::default();
    let err = unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, access, &mut raw) };
    if err != ERROR_SUCCESS {
        return Err(err);
    }
    Ok(RegKey(raw))
}

fn read_approved(key: Option<&RegKey>, name: &str) -> bool {
    let Some(key) = key else { return tasks_core::startup::enabled(None) };
    let name_w = HSTRING::from(name);
    let mut buf = [0u8; 32];
    let mut len = buf.len() as u32;
    let err = unsafe { RegGetValueW(key.0, None, &name_w, RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    if err == ERROR_SUCCESS {
        let n = (len as usize).min(buf.len());
        return tasks_core::startup::enabled(Some(&buf[..n]));
    }
    if err == ERROR_MORE_DATA {
        let mut big = vec![0u8; len as usize];
        let err = unsafe { RegGetValueW(key.0, None, &name_w, RRF_RT_REG_BINARY, None, Some(big.as_mut_ptr().cast()), Some(&mut len)) };
        if err == ERROR_SUCCESS {
            let n = (len as usize).min(big.len());
            return tasks_core::startup::enabled(Some(&big[..n]));
        }
    }
    tasks_core::startup::enabled(None)
}

fn decode_utf16_bytes(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

fn expand_env(s: &str) -> String {
    let src = HSTRING::from(s);
    let need = unsafe { ExpandEnvironmentStringsW(&src, None) };
    if need == 0 {
        return s.to_string();
    }
    let mut buf = vec![0u16; need as usize];
    let got = unsafe { ExpandEnvironmentStringsW(&src, Some(&mut buf)) };
    if got == 0 || got as usize > buf.len() {
        return s.to_string();
    }
    let end = buf[..got as usize].iter().position(|&c| c == 0).unwrap_or(got as usize);
    String::from_utf16_lossy(&buf[..end])
}

fn strip_ext(key: &str) -> String {
    match key.rfind('.') {
        Some(i) if i > 0 => key[..i].to_string(),
        _ => key.to_string(),
    }
}

fn ver_bytes(data: &[u8], ptr: *mut std::ffi::c_void, byte_len: usize) -> Option<&[u8]> {
    let start = (ptr as usize).checked_sub(data.as_ptr() as usize)?;
    let end = start.checked_add(byte_len)?;
    data.get(start..end)
}

fn ver_str(data: &[u8], sub: &str) -> String {
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let mut len = 0u32;
    let ok = unsafe { VerQueryValueW(data.as_ptr().cast(), &HSTRING::from(sub), &mut ptr, &mut len) };
    if !ok.as_bool() || ptr.is_null() || len == 0 {
        return String::new();
    }
    let Some(byte_len) = (len as usize).checked_mul(2) else { return String::new() };
    let Some(bytes) = ver_bytes(data, ptr, byte_len) else { return String::new() };
    decode_utf16_bytes(bytes).trim().to_string()
}

fn version_info(path: &str) -> (String, String) {
    let wpath = HSTRING::from(path);
    let size = unsafe { GetFileVersionInfoSizeW(&wpath, None) };
    if size == 0 {
        return (String::new(), String::new());
    }
    let mut data = vec![0u8; size as usize];
    if unsafe { GetFileVersionInfoW(&wpath, None, size, data.as_mut_ptr().cast()) }.is_err() {
        return (String::new(), String::new());
    }
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let mut len = 0u32;
    let mut pairs = Vec::new();
    if unsafe { VerQueryValueW(data.as_ptr().cast(), w!(r"\VarFileInfo\Translation"), &mut ptr, &mut len) }.as_bool() && !ptr.is_null() && len >= 4 {
        let count = len as usize / 4;
        if let Some(bytes) = ver_bytes(&data, ptr, count * 4) {
            for chunk in bytes.as_chunks::<4>().0 {
                pairs.push((u16::from_le_bytes([chunk[0], chunk[1]]), u16::from_le_bytes([chunk[2], chunk[3]])));
            }
        }
    }
    let mut desc = String::new();
    let mut publisher = String::new();
    for (lang, cp) in pairs.into_iter().chain([(0x0409, 0x04B0), (0x0409, 0x04E4), (0x0000, 0x04B0)]) {
        if desc.is_empty() {
            desc = ver_str(&data, &format!(r"\StringFileInfo\{lang:04x}{cp:04x}\FileDescription"));
        }
        if publisher.is_empty() {
            publisher = ver_str(&data, &format!(r"\StringFileInfo\{lang:04x}{cp:04x}\CompanyName"));
        }
        if !desc.is_empty() && !publisher.is_empty() {
            break;
        }
    }
    (desc, publisher)
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    let p = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    if p.is_null() {
        return None;
    }
    let s = unsafe {
        let out = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        out
    }?;
    (!s.is_empty()).then(|| PathBuf::from(s))
}

fn lnk_target(lnk: &Path) -> Option<String> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(lnk.as_os_str()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).ok()?;
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let target = String::from_utf16_lossy(&buf[..end]);
        (!target.is_empty()).then(|| expand_env(&target))
    }
}

fn make_entry(source: Source, key: String, path: String, approved: Option<&RegKey>) -> Startup {
    let (desc, publisher) = if path.is_empty() { (String::new(), String::new()) } else { version_info(&path) };
    let title = if desc.is_empty() { strip_ext(&key) } else { desc };
    let enabled = read_approved(approved, &key);
    Startup { source, key, title, publisher, path, enabled }
}

fn list_run(source: Source, root: HKEY, view: REG_SAM_FLAGS, out: &mut Vec<Startup>) {
    let Ok(key) = open_key(root, RUN_KEY, KEY_READ | view) else { return };
    let (aroot, apath) = approved_where(source);
    let approved = open_key(aroot, apath, KEY_READ | KEY_WOW64_64KEY).ok();
    let mut name_buf = vec![0u16; 256];
    let mut data_buf = vec![0u8; 1024];
    let mut idx = 0u32;
    loop {
        let mut name_len = name_buf.len() as u32;
        let mut data_len = data_buf.len() as u32;
        let mut kind = 0u32;
        let err = unsafe { RegEnumValueW(key.0, idx, Some(PWSTR(name_buf.as_mut_ptr())), &mut name_len, None, Some(&mut kind), Some(data_buf.as_mut_ptr()), Some(&mut data_len)) };
        if err == ERROR_MORE_DATA {
            let mut want_name = name_buf.len();
            let want_data = data_buf.len().max(data_len as usize);
            // RegEnumValueW does not report the required name length when it overflows.
            if name_len as usize >= want_name.saturating_sub(1) || want_data == data_buf.len() {
                want_name = want_name.saturating_mul(2).max(name_len as usize + 2);
            }
            if want_name > 65_536 || want_data > 1_048_576 {
                idx += 1;
                continue;
            }
            name_buf.resize(want_name, 0);
            data_buf.resize(want_data, 0);
            continue;
        }
        if err != ERROR_SUCCESS {
            break;
        }
        idx += 1;
        if kind != REG_SZ.0 && kind != REG_EXPAND_SZ.0 {
            continue;
        }
        let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        if name.is_empty() {
            continue;
        }
        let raw_cmd = decode_utf16_bytes(&data_buf[..data_len as usize]);
        let cmd = if kind == REG_EXPAND_SZ.0 { expand_env(&raw_cmd) } else { raw_cmd };
        let path = tasks_core::startup::program(&cmd, |p| Path::new(p).is_file()).unwrap_or_default();
        out.push(make_entry(source, name, path, approved.as_ref()));
    }
}

fn list_folder(source: Source, folder: &GUID, out: &mut Vec<Startup>) {
    let Some(dir) = known_folder(folder) else { return };
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let (aroot, apath) = approved_where(source);
    let approved = open_key(aroot, apath, KEY_READ | KEY_WOW64_64KEY).ok();
    for entry in entries.flatten() {
        let key = entry.file_name().to_string_lossy().into_owned();
        if key.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        let item_path = entry.path();
        if item_path.is_dir() {
            continue;
        }
        let is_lnk = item_path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        let path = if is_lnk { lnk_target(&item_path).unwrap_or_default() } else { item_path.to_string_lossy().into_owned() };
        out.push(make_entry(source, key, path, approved.as_ref()));
    }
}

pub fn list() -> Vec<Startup> {
    let mut out = Vec::new();
    list_run(Source::UserRun, HKEY_CURRENT_USER, KEY_WOW64_64KEY, &mut out);
    list_run(Source::MachineRun, HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY, &mut out);
    list_run(Source::MachineRun32, HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY, &mut out);
    list_folder(Source::UserFolder, &FOLDERID_Startup, &mut out);
    list_folder(Source::CommonFolder, &FOLDERID_CommonStartup, &mut out);
    out.sort_by_key(|a| a.title.to_lowercase());
    out
}

pub fn set(item: &Startup, on: bool) -> Result<(), Fail> {
    let (root, path) = approved_where(item.source);
    let mut raw = HKEY::default();
    let err = unsafe { RegCreateKeyExW(root, &HSTRING::from(path), None, None, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE | KEY_WOW64_64KEY, None, &mut raw, None) };
    if err != ERROR_SUCCESS {
        return Err(win32_fail(err));
    }
    let key = RegKey(raw);
    let ft = unsafe { GetSystemTimeAsFileTime() };
    let now = (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime);
    let bytes = tasks_core::startup::approved(on, now);
    let err = unsafe { RegSetValueExW(key.0, &HSTRING::from(&item.key), None, REG_BINARY, Some(&bytes)) };
    if err != ERROR_SUCCESS {
        return Err(win32_fail(err));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::RegDeleteKeyValueW;

    #[test]
    #[ignore = "writes a value of its own into the registry and takes it away again"]
    fn switching_off_is_what_windows_reads() {
        let (root, path) = approved_where(Source::UserRun);
        let item = Startup { source: Source::UserRun, key: "WindowsShellTasksTest".into(), title: String::new(), publisher: String::new(), path: String::new(), enabled: true };
        let now = || read_approved(open_key(root, path, KEY_READ | KEY_WOW64_64KEY).ok().as_ref(), &item.key);
        let seen = (now(), set(&item, false), now(), set(&item, true), now());
        let gone = unsafe { RegDeleteKeyValueW(root, &HSTRING::from(path), &HSTRING::from(&item.key)) };
        assert_eq!(seen, (true, Ok(()), false, Ok(()), true));
        assert_eq!(gone, ERROR_SUCCESS);
    }
}
