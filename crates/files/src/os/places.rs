//! The user's own folders and the drives.
use super::util::{take, text, wide, worker, Com};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Profile,
    Desktop,
    Downloads,
    Documents,
    Pictures,
    Music,
    Videos,
    OneDrive,
}

fn known_folder(id: &GUID) -> Option<String> {
    // Asked this way Windows neither creates nor checks the folder.
    let p = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None) }.ok()?;
    Some(take(p)).filter(|p| !p.is_empty())
}

/// The folders that exist for this user, wherever they were moved to.
pub fn known() -> Vec<(Place, String)> {
    let mut out: Vec<(Place, String)> = [
        (Place::Profile, FOLDERID_Profile),
        (Place::Desktop, FOLDERID_Desktop),
        (Place::Downloads, FOLDERID_Downloads),
        (Place::Documents, FOLDERID_Documents),
        (Place::Pictures, FOLDERID_Pictures),
        (Place::Music, FOLDERID_Music),
        (Place::Videos, FOLDERID_Videos),
    ]
    .iter()
    .filter_map(|(place, id)| known_folder(id).map(|p| (*place, p)))
    .collect();
    if let Ok(p) = std::env::var("OneDrive") {
        if !p.is_empty() {
            out.push((Place::OneDrive, p));
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Cd,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    /// Such as `C:\`.
    pub root: String,
    pub kind: DriveKind,
    pub label: String,
    /// Bytes, when the drive answered.
    pub total: Option<u64>,
    pub free: Option<u64>,
}

fn kind_of(root: &str) -> DriveKind {
    // The numbers of `DRIVE_REMOVABLE` and its fellows.
    match unsafe { GetDriveTypeW(PCWSTR(wide(root).as_ptr())) } {
        2 => DriveKind::Removable,
        3 => DriveKind::Fixed,
        4 => DriveKind::Network,
        5 => DriveKind::Cd,
        _ => DriveKind::Other,
    }
}

/// The drive letters in use and their kinds. Asks no drive anything, so it answers at once.
pub fn drive_list() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| {
            let root = format!(r"{}:\", (b'A' + i) as char);
            let kind = kind_of(&root);
            Drive { root, kind, label: String::new(), total: None, free: None }
        })
        .collect()
}

/// Label and sizes. An empty reader says no at once; a dead network drive may take very long.
fn ask(mut d: Drive) -> Drive {
    let root = wide(&d.root);
    let mut label = [0u16; 261];
    if unsafe { GetVolumeInformationW(PCWSTR(root.as_ptr()), Some(&mut label), None, None, None, None) }.is_ok() {
        d.label = text(&label);
        let (mut free, mut total) = (0, 0);
        if unsafe { GetDiskFreeSpaceExW(PCWSTR(root.as_ptr()), Some(&mut free), Some(&mut total), None) }.is_ok() {
            (d.total, d.free) = (Some(total), Some(free));
        }
    }
    d
}

/// The drives with what they say about themselves within `patience`; the others stay without sizes. It waits, so not
/// for the window's thread. A drive still being asked from before is not asked again.
pub fn drives(patience: Duration) -> Vec<Drive> {
    static ASKING: AtomicU32 = AtomicU32::new(0);
    let mut out = drive_list();
    let (tx, rx) = mpsc::channel();
    for d in &out {
        let bit = 1u32 << (d.root.as_bytes()[0].to_ascii_uppercase() - b'A');
        if ASKING.fetch_or(bit, SeqCst) & bit != 0 {
            continue;
        }
        let (d, tx) = (d.clone(), tx.clone());
        let started = worker("drive", Com::Shared, move || {
            let d = ask(d);
            ASKING.fetch_and(!bit, SeqCst);
            let _ = tx.send(d);
        });
        if started.is_err() {
            ASKING.fetch_and(!bit, SeqCst);
        }
    }
    drop(tx);
    let end = Instant::now() + patience;
    while let Ok(d) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        if let Some(o) = out.iter_mut().find(|o| o.root == d.root) {
            *o = d;
        }
    }
    out
}

/// Drive letters that appeared or went, out of a `WM_DEVICECHANGE`. Every top-level window gets these unasked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriveChange {
    pub arrived: bool,
    pub roots: Vec<String>,
}

/// # Safety
/// The arguments must be those of a message that Windows sent to a window.
pub unsafe fn drive_change(message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<DriveChange> {
    let event = wparam.0 as u32;
    if message != WM_DEVICECHANGE || (event != DBT_DEVICEARRIVAL && event != DBT_DEVICEREMOVECOMPLETE) || lparam.0 == 0 {
        return None;
    }
    let head = unsafe { &*(lparam.0 as *const DEV_BROADCAST_HDR) };
    if head.dbch_devicetype != DBT_DEVTYP_VOLUME {
        return None;
    }
    let mask = unsafe { (*(lparam.0 as *const DEV_BROADCAST_VOLUME)).dbcv_unitmask };
    let roots = (0..26u8).filter(|i| mask & (1 << i) != 0).map(|i| format!(r"{}:\", (b'A' + i) as char)).collect();
    Some(DriveChange { arrived: event == DBT_DEVICEARRIVAL, roots })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_profile_is_known() {
        let v = known();
        let profile = &v.iter().find(|(p, _)| *p == Place::Profile).unwrap().1;
        assert!(std::path::Path::new(profile).is_dir(), "{profile}");
    }
    #[test]
    fn the_system_drive_has_a_size() {
        let system = format!(r"{}\", std::env::var("SystemDrive").unwrap().to_uppercase());
        let v = drives(Duration::from_secs(10));
        let c = v.iter().find(|d| d.root == system).unwrap();
        assert_eq!(c.kind, DriveKind::Fixed);
        assert!(c.total.unwrap() >= c.free.unwrap() && c.total.unwrap() > 0);
    }
    #[test]
    fn reads_the_news_of_a_new_drive() {
        let v = DEV_BROADCAST_VOLUME { dbcv_size: size_of::<DEV_BROADCAST_VOLUME>() as u32, dbcv_devicetype: DBT_DEVTYP_VOLUME.0, dbcv_unitmask: 0b10100, ..Default::default() };
        let l = LPARAM(&v as *const _ as isize);
        let got = unsafe { drive_change(WM_DEVICECHANGE, WPARAM(DBT_DEVICEARRIVAL as usize), l) }.unwrap();
        assert_eq!(got, DriveChange { arrived: true, roots: vec![r"C:\".into(), r"E:\".into()] });
        assert_eq!(unsafe { drive_change(WM_CLOSE, WPARAM(DBT_DEVICEARRIVAL as usize), l) }, None);
    }
}
