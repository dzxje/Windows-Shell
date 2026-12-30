//! The registry of Windows, and telling Windows that something changed.
use crate::plan::{self, Error, Part, Registry, Report, Status, Value};
use std::io;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, LPARAM, WIN32_ERROR, WPARAM};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use windows::Win32::UI::WindowsAndMessaging::{SendNotifyMessageW, HWND_BROADCAST, WM_SETTINGCHANGE};

const CLASSES: &str = r"Software\Classes";

/// The keys below one key of the current user. Nothing else can be reached through it.
pub struct WinRegistry {
    base: String,
}

fn check(e: WIN32_ERROR) -> io::Result<()> {
    e.ok().map_err(|_| io::Error::from_raw_os_error(e.0 as i32))
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

impl WinRegistry {
    /// `base` is a key under `HKEY_CURRENT_USER`.
    pub fn new(base: &str) -> WinRegistry {
        WinRegistry { base: base.to_string() }
    }
    fn path(&self, key: &str) -> HSTRING {
        HSTRING::from(format!(r"{}\{key}", self.base))
    }
    fn open(&self, key: &str, access: REG_SAM_FLAGS) -> io::Result<Option<Key>> {
        let mut k = HKEY::default();
        let e = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &self.path(key), None, access, &mut k) };
        if e == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        check(e)?;
        Ok(Some(Key(k)))
    }
}

impl Registry for WinRegistry {
    fn get(&self, key: &str, name: &str) -> io::Result<Option<Value>> {
        let Some(k) = self.open(key, KEY_QUERY_VALUE)? else { return Ok(None) };
        let name = HSTRING::from(name);
        loop {
            let (mut kind, mut n) = (REG_VALUE_TYPE::default(), 0u32);
            let e = unsafe { RegQueryValueExW(k.0, &name, None, Some(&mut kind), None, Some(&mut n)) };
            if e == ERROR_FILE_NOT_FOUND {
                return Ok(None);
            }
            check(e)?;
            let mut data = vec![0u8; n as usize];
            let e = unsafe { RegQueryValueExW(k.0, &name, None, Some(&mut kind), Some(data.as_mut_ptr()), Some(&mut n)) };
            // It grew in between.
            if e == ERROR_MORE_DATA {
                continue;
            }
            check(e)?;
            data.truncate(n as usize);
            return Ok(Some(Value { kind: kind.0, data }));
        }
    }
    fn key_exists(&self, key: &str) -> io::Result<bool> {
        Ok(self.open(key, KEY_QUERY_VALUE)?.is_some())
    }
    fn set(&mut self, key: &str, name: &str, value: &Value) -> io::Result<()> {
        let mut k = HKEY::default();
        check(unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, &self.path(key), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut k, None) })?;
        let k = Key(k);
        check(unsafe { RegSetValueExW(k.0, &HSTRING::from(name), None, REG_VALUE_TYPE(value.kind), Some(&value.data)) })
    }
    fn delete_value(&mut self, key: &str, name: &str) -> io::Result<()> {
        let Some(k) = self.open(key, KEY_SET_VALUE)? else { return Ok(()) };
        let e = unsafe { RegDeleteValueW(k.0, &HSTRING::from(name)) };
        if e == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        check(e)
    }
    fn delete_if_empty(&mut self, key: &str) -> io::Result<()> {
        let Some(k) = self.open(key, KEY_QUERY_VALUE)? else { return Ok(()) };
        let (mut keys, mut values) = (0u32, 0u32);
        check(unsafe { RegQueryInfoKeyW(k.0, None, None, None, Some(&mut keys), None, None, Some(&mut values), None, None, None, None) })?;
        drop(k);
        if keys == 0 && values == 0 {
            check(unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &self.path(key)) })?;
        }
        Ok(())
    }
}

/// `%LOCALAPPDATA%\WindowsShell`, apart from the programs, so that it outlives them.
pub fn data_dir() -> io::Result<PathBuf> {
    // Never somewhere temporary: the record of what was there before must not get lost.
    let base = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).ok_or_else(|| io::Error::other("LOCALAPPDATA is not set"))?;
    Ok(PathBuf::from(base).join("WindowsShell"))
}
pub fn journal_path(part: Part) -> io::Result<PathBuf> {
    Ok(data_dir()?.join(part.journal()))
}

fn changed() {
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        // Barely looks again at what Win+E is to open.
        let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(0));
    }
}

/// What Win+E is to open, if that is a program of ours that is there. Newer versions of Windows 11 (seen on build 26300) open File
/// Explorer whatever the registry says, so Barely, which hears the keys first, goes by this.
pub fn win_e() -> Option<String> {
    let exe = plan::win_e(&WinRegistry::new(CLASSES))?;
    std::path::Path::new(&exe).is_file().then_some(exe)
}

/// Makes the program at `exe` open folders and drives, or Win+E, for this user.
pub fn make_default(part: Part, exe: &str) -> Result<(), Error> {
    if !std::path::Path::new(exe).is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, exe).into());
    }
    let done = plan::enable(part, &mut WinRegistry::new(CLASSES), &journal_path(part)?, exe);
    changed();
    done
}
/// Puts back what was there.
pub fn undo_default(part: Part) -> Result<Report, Error> {
    let journal = journal_path(part)?;
    let done = plan::disable(part, &mut WinRegistry::new(CLASSES), &journal);
    changed();
    // Only if nothing else is in it.
    if done.is_ok() {
        if let Some(dir) = journal.parent() {
            let _ = std::fs::remove_dir(dir);
        }
    }
    done
}
/// Puts back everything. One that fails does not keep the other from being put back.
pub fn undo_all() -> Result<Report, Error> {
    let [a, b] = Part::ALL.map(undo_default);
    let mut all = a?;
    all.add(b?);
    Ok(all)
}
pub fn state(part: Part, exe: &str) -> Result<Status, Error> {
    plan::status(part, &WinRegistry::new(CLASSES), &journal_path(part)?, exe)
}

/// Whether folders, or Win+E, still open with that very program, if only in part.
pub fn leads_here(part: Part, exe: &str) -> Result<bool, Error> {
    plan::leads_to(part, &WinRegistry::new(CLASSES), exe)
}

/// Hands a command line to File Explorer. The same one twice within three seconds is not handed on again, so that nothing can
/// go round in circles between it and us.
pub fn explorer(line: &str) -> io::Result<()> {
    if let Ok(dir) = data_dir() {
        let stamp = dir.join("handback.txt");
        let recent = stamp.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a.as_secs() < 3);
        if recent && std::fs::read_to_string(&stamp).is_ok_and(|s| s == line) {
            return Ok(());
        }
        let _ = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&stamp, line));
    }
    let windows = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    std::process::Command::new(windows.join("explorer.exe")).raw_arg(line).spawn().map(drop)
}
