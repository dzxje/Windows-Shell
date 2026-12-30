//! Who is signed in.
use tasks_core::model::Session;
use windows::core::PWSTR;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::Threading::GetCurrentProcessId;

fn text(session: u32, what: WTS_INFO_CLASS) -> String {
    let (mut p, mut bytes) = (PWSTR::null(), 0u32);
    if unsafe { WTSQuerySessionInformationW(None, session, what, &mut p, &mut bytes) }.is_err() || p.is_null() {
        return String::new();
    }
    let s = String::from_utf16_lossy(unsafe { p.as_wide() });
    unsafe { WTSFreeMemory(p.0.cast()) };
    s
}

pub fn list() -> Vec<Session> {
    let (mut all, mut n) = (std::ptr::null_mut::<WTS_SESSION_INFOW>(), 0u32);
    if unsafe { WTSEnumerateSessionsW(None, 0, 1, &mut all, &mut n) }.is_err() || all.is_null() {
        return vec![];
    }
    let mut mine = u32::MAX;
    let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut mine) };
    let found: Vec<(u32, WTS_CONNECTSTATE_CLASS)> = unsafe { std::slice::from_raw_parts(all, n as usize) }.iter().map(|s| (s.SessionId, s.State)).collect();
    unsafe { WTSFreeMemory(all.cast()) };
    // The one of the services and the one that waits for somebody have no name.
    found.into_iter().map(|(id, state)| Session { id, user: text(id, WTSUserName), away: state != WTSActive, mine: id == mine }).filter(|s| !s.user.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn whoever_is_there_has_a_name() {
        // A computer that only runs tests may have nobody.
        let all = super::list();
        assert!(all.iter().all(|s| !s.user.is_empty()) && all.iter().filter(|s| s.mine).count() <= 1);
    }
}
