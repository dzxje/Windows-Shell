//! Actions on processes and files: end, efficiency mode, reveal in Explorer, elevation check.
use tasks_core::model::{Fail, Id};
use windows::core::{Error, HSTRING};
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, STILL_ACTIVE};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, GetPriorityClass, GetProcessTimes, OpenProcess, OpenProcessToken, ProcessPowerThrottling, SetPriorityClass, SetProcessInformation, TerminateProcess,
    IDLE_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, PROCESS_ACCESS_RIGHTS, PROCESS_CREATION_FLAGS, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{SHOpenFolderAndSelectItems, SHParseDisplayName};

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

struct Pidl(*mut ITEMIDLIST);

impl Drop for Pidl {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CoTaskMemFree(Some(self.0.cast())) };
        }
    }
}

fn fail(e: Error) -> Fail {
    let code = e.code();
    if code == ERROR_ACCESS_DENIED.to_hresult() {
        Fail::Denied
    } else {
        Fail::Other(code.0)
    }
}

fn exited(h: HANDLE) -> bool {
    let mut code = 0u32;
    unsafe { GetExitCodeProcess(h, &mut code) }.is_ok() && code != STILL_ACTIVE.0 as u32
}

fn open(id: Id, access: PROCESS_ACCESS_RIGHTS) -> Result<Handle, Fail> {
    let raw = unsafe { OpenProcess(access, false, id.pid) }.map_err(|e| {
        let code = e.code();
        if code == ERROR_ACCESS_DENIED.to_hresult() {
            Fail::Denied
        } else if code == ERROR_INVALID_PARAMETER.to_hresult() {
            Fail::Gone
        } else {
            Fail::Other(code.0)
        }
    })?;
    let h = Handle(raw);
    if exited(h.0) {
        return Err(Fail::Gone);
    }
    let (mut created, mut exit, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetProcessTimes(h.0, &mut created, &mut exit, &mut kernel, &mut user) }.map_err(fail)?;
    // Reject reused PIDs by verifying creation time on the opened handle.
    let start = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    if start != id.start {
        return Err(Fail::Gone);
    }
    Ok(h)
}

pub fn end(id: Id) -> Result<(), Fail> {
    let h = open(id, PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION)?;
    unsafe { TerminateProcess(h.0, 1) }.map_err(|e| if exited(h.0) { Fail::Gone } else { fail(e) })
}

pub fn efficiency(id: Id, on: bool) -> Result<(), Fail> {
    let h = open(id, PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION)?;
    let prev = unsafe { GetPriorityClass(h.0) };
    let priority = if on { IDLE_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS };
    unsafe { SetPriorityClass(h.0, priority) }.map_err(|e| if exited(h.0) { Fail::Gone } else { fail(e) })?;
    let mask = if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 };
    let state = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: mask, StateMask: mask };
    let res = unsafe { SetProcessInformation(h.0, ProcessPowerThrottling, (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(), size_of_val(&state) as u32) };
    if let Err(e) = res {
        if prev != 0 {
            let _ = unsafe { SetPriorityClass(h.0, PROCESS_CREATION_FLAGS(prev)) };
        }
        return Err(if exited(h.0) { Fail::Gone } else { fail(e) });
    }
    Ok(())
}

pub fn reveal(path: &str) -> Result<(), Fail> {
    let mut raw: *mut ITEMIDLIST = std::ptr::null_mut();
    unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut raw, 0, None) }.map_err(fail)?;
    let pidl = Pidl(raw);
    if pidl.0.is_null() {
        return Err(Fail::Gone);
    }
    unsafe { SHOpenFolderAndSelectItems(pidl.0, None, 0) }.map_err(fail)
}

pub fn elevated() -> bool {
    let mut raw = HANDLE::default();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) }.is_err() {
        return false;
    }
    let token = Handle(raw);
    let mut info = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    let ok = unsafe { GetTokenInformation(token.0, TokenElevation, Some((&mut info as *mut TOKEN_ELEVATION).cast()), size_of::<TOKEN_ELEVATION>() as u32, &mut len) }.is_ok();
    ok && info.TokenIsElevated != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::procs::Sampler;
    use std::process::{Child, Command, Stdio};

    /// A process of our own that waits for half a minute at most.
    fn child() -> (Child, Id) {
        let c = Command::new("ping.exe").args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap();
        let id = Sampler::new().sample().iter().find(|p| p.id.pid == c.id()).unwrap().id;
        (c, id)
    }

    #[test]
    fn only_the_process_that_was_meant_is_ended() {
        let (mut c, id) = child();
        assert_eq!(end(Id { start: id.start + 1, ..id }), Err(Fail::Gone), "the number was used again by another one");
        assert!(c.try_wait().unwrap().is_none());
        assert_eq!(end(id), Ok(()));
        c.wait().unwrap();
        assert_eq!(end(id), Err(Fail::Gone));
    }

    #[test]
    fn efficiency_comes_and_goes() {
        let (mut c, id) = child();
        let mut s = Sampler::new();
        let mut efficient = || s.sample().iter().find(|p| p.id == id).is_some_and(|p| p.efficient);
        let seen = (efficient(), efficiency(id, true), efficient(), efficiency(id, false), efficient());
        let _ = c.kill();
        let _ = c.wait();
        assert_eq!(seen, (false, Ok(()), true, Ok(()), false));
    }
}
