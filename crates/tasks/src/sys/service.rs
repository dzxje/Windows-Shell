//! The services of Windows: what there is, and starting and stopping one.
use std::time::{Duration, Instant};
use tasks_core::model::{Fail, Run, Service, Verb};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Services::*;

/// How long one may take to stop before it is started again, and to start before that is called a failure.
const PATIENCE: Duration = Duration::from_secs(25);

struct Handle(SC_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

fn fail(e: Error) -> Fail {
    let is = |w: WIN32_ERROR| e.code() == w.to_hresult();
    if is(ERROR_ACCESS_DENIED) {
        Fail::Denied
    } else if is(ERROR_SERVICE_DOES_NOT_EXIST) || is(ERROR_INVALID_NAME) {
        Fail::Missing
    } else if is(ERROR_SERVICE_NOT_ACTIVE) || is(ERROR_SERVICE_ALREADY_RUNNING) {
        Fail::Gone
    } else if is(ERROR_DEPENDENT_SERVICES_RUNNING) {
        Fail::Needed
    } else {
        Fail::Other(e.code().0)
    }
}

fn manager(access: u32) -> std::result::Result<Handle, Fail> {
    unsafe { OpenSCManagerW(None, None, access) }.map(Handle).map_err(fail)
}

fn open(name: &str, access: u32) -> std::result::Result<Handle, Fail> {
    let m = manager(SC_MANAGER_CONNECT)?;
    unsafe { OpenServiceW(m.0, &HSTRING::from(name), access) }.map(Handle).map_err(fail)
}

fn state(s: SERVICE_STATUS_CURRENT_STATE) -> Run {
    match s {
        SERVICE_RUNNING => Run::Running,
        SERVICE_START_PENDING | SERVICE_CONTINUE_PENDING => Run::Starting,
        SERVICE_STOP_PENDING | SERVICE_PAUSE_PENDING => Run::Stopping,
        SERVICE_PAUSED => Run::Paused,
        _ => Run::Stopped,
    }
}

/// All of them, drivers left out.
pub fn list() -> Vec<Service> {
    let Ok(m) = manager(SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE) else { return vec![] };
    let mut buf: Vec<u64> = vec![0; 32 * 1024];
    for _ in 0..4 {
        let (mut needed, mut n, mut resume) = (0u32, 0u32, 0u32);
        // Words, so that what Windows writes lies at an address it may be read from.
        let bytes = unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), buf.len() * 8) };
        let r = unsafe { EnumServicesStatusExW(m.0, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_STATE_ALL, Some(bytes), &mut needed, &mut n, Some(&mut resume), PCWSTR::null()) };
        match r {
            Ok(()) => {
                let all = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(), n as usize) };
                return all
                    .iter()
                    .map(|s| {
                        let p = &s.ServiceStatusProcess;
                        let text = |t: PWSTR| if t.is_null() { String::new() } else { String::from_utf16_lossy(unsafe { t.as_wide() }) };
                        Service {
                            name: text(s.lpServiceName),
                            title: text(s.lpDisplayName),
                            state: state(p.dwCurrentState),
                            pid: p.dwProcessId,
                            can_stop: p.dwControlsAccepted & SERVICE_ACCEPT_STOP != 0,
                        }
                    })
                    .collect();
            }
            Err(e) if e.code() == ERROR_MORE_DATA.to_hresult() => buf.resize(buf.len() + (needed as usize).div_ceil(8) + 1024, 0),
            Err(_) => return vec![],
        }
    }
    vec![]
}

/// What it says about itself.
pub fn about(name: &str) -> Option<String> {
    let s = open(name, SERVICE_QUERY_CONFIG).ok()?;
    let mut needed = 0u32;
    let _ = unsafe { QueryServiceConfig2W(s.0, SERVICE_CONFIG_DESCRIPTION, None, &mut needed) };
    let mut buf: Vec<u64> = vec![0; (needed as usize).div_ceil(8).max(1)];
    let bytes = unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), buf.len() * 8) };
    unsafe { QueryServiceConfig2W(s.0, SERVICE_CONFIG_DESCRIPTION, Some(bytes), &mut needed) }.ok()?;
    let d = unsafe { &*buf.as_ptr().cast::<SERVICE_DESCRIPTIONW>() };
    (!d.lpDescription.is_null()).then(|| String::from_utf16_lossy(unsafe { d.lpDescription.as_wide() }).trim().to_string()).filter(|t| !t.is_empty())
}

fn now(s: &Handle) -> std::result::Result<(Run, u32), Fail> {
    let mut p = SERVICE_STATUS_PROCESS::default();
    let bytes = unsafe { std::slice::from_raw_parts_mut((&mut p as *mut SERVICE_STATUS_PROCESS).cast::<u8>(), size_of::<SERVICE_STATUS_PROCESS>()) };
    let mut needed = 0;
    unsafe { QueryServiceStatusEx(s.0, SC_STATUS_PROCESS_INFO, Some(bytes), &mut needed) }.map_err(fail)?;
    Ok((state(p.dwCurrentState), p.dwProcessId))
}

fn wait(s: &Handle, wanted: Run) -> std::result::Result<(), Fail> {
    let until = Instant::now() + PATIENCE;
    loop {
        let (state, _) = now(s)?;
        if state == wanted {
            return Ok(());
        }
        // One that gave up on the way, or time is up.
        if (wanted == Run::Running && state == Run::Stopped) || Instant::now() > until {
            return Err(Fail::Other(ERROR_SERVICE_REQUEST_TIMEOUT.to_hresult().0));
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// Only while it runs as the process that was shown, so that nothing is stopped that was started anew meanwhile.
/// Waits until it is done, so not for the thread that reads the numbers.
pub fn control(name: &str, pid: u32, verb: Verb) -> std::result::Result<(), Fail> {
    let access = match verb {
        Verb::Start => SERVICE_START,
        Verb::Stop => SERVICE_STOP,
        Verb::Restart => SERVICE_START | SERVICE_STOP,
    };
    let s = open(name, access | SERVICE_QUERY_STATUS)?;
    if now(&s)?.1 != pid {
        return Err(Fail::Gone);
    }
    if verb != Verb::Start {
        let mut last = SERVICE_STATUS::default();
        unsafe { ControlService(s.0, SERVICE_CONTROL_STOP, &mut last) }.map_err(fail)?;
        wait(&s, Run::Stopped)?;
    }
    if verb != Verb::Stop {
        unsafe { StartServiceW(s.0, None) }.map_err(fail)?;
        wait(&s, Run::Running)?;
    }
    Ok(())
}

// Nothing here starts or stops a service of the computer it runs on.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_services_of_this_computer() {
        let all = list();
        let rpc = all.iter().find(|s| s.name.eq_ignore_ascii_case("RpcSs")).expect("every Windows has it");
        assert!(rpc.state == Run::Running && rpc.pid > 0 && !rpc.title.is_empty() && !rpc.can_stop, "{rpc:?}");
        assert!(all.iter().all(|s| s.state != Run::Stopped || s.pid == 0));
        assert!(about("RpcSs").is_some());
    }

    #[test]
    fn what_is_not_there_or_not_meant_is_left_alone() {
        let none = "WindowsShell-no-such-service";
        assert_eq!(about(none), None);
        for verb in [Verb::Start, Verb::Stop, Verb::Restart] {
            assert_eq!(control(none, 0, verb), Err(Fail::Missing));
        }
    }

    #[test]
    fn stopping_needs_rights() {
        // Only asks for the right and lets go again.
        let r = open("RpcSs", SERVICE_STOP).map(|_| ());
        assert!(r.is_ok() == crate::sys::act::elevated() || r == Err(Fail::Denied), "{r:?}");
    }
}
