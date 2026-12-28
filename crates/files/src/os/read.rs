//! Reading a folder, a batch at a time. Only the folder's own listing is read; no file is opened.
use super::util::{long_path, wide, win32};
use files_core::entry::{Entry, Flags};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    NotFound,
    Denied,
    /// A drive with nothing in it.
    NotReady,
    Network,
    Other(u32),
}
impl ReadError {
    pub fn of(code: u32) -> ReadError {
        match code {
            2 | 3 | 15 | 123 | 161 => ReadError::NotFound,
            5 | 86 | 1326 => ReadError::Denied,
            21 | 1112 => ReadError::NotReady,
            51..=55 | 59 | 64 | 65 | 67 | 121 | 1203 | 1222 | 1231 | 1232 => ReadError::Network,
            c => ReadError::Other(c),
        }
    }
}

/// The first batch is small, so that the window fills at once; later ones are big, so that it is not redrawn often.
const FIRST: (usize, Duration) = (200, Duration::from_millis(30));
const LATER: (usize, Duration) = (2000, Duration::from_millis(150));
/// Seconds from 1601 to 1970.
const EPOCH: i64 = 11_644_473_600;

fn seconds(t: FILETIME) -> i64 {
    let ticks = (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    if ticks == 0 {
        0
    } else {
        (ticks / 10_000_000) as i64 - EPOCH
    }
}

/// What the listing says about one name. `tag` is the kind of reparse point, if it is one.
fn flags(attributes: u32, tag: u32) -> Flags {
    let has = |a: FILE_FLAGS_AND_ATTRIBUTES| attributes & a.0 != 0;
    Flags {
        dir: has(FILE_ATTRIBUTE_DIRECTORY),
        hidden: has(FILE_ATTRIBUTE_HIDDEN),
        system: has(FILE_ATTRIBUTE_SYSTEM),
        readonly: has(FILE_ATTRIBUTE_READONLY),
        // Links and junctions have this bit in their tag; cloud files and the like do not.
        link: has(FILE_ATTRIBUTE_REPARSE_POINT) && tag & 0x2000_0000 != 0,
        cloud: has(FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) || has(FILE_ATTRIBUTE_RECALL_ON_OPEN) || has(FILE_ATTRIBUTE_OFFLINE),
    }
}

fn entry(d: &WIN32_FIND_DATAW) -> Option<Entry> {
    let len = d.cFileName.iter().position(|c| *c == 0).unwrap_or(d.cFileName.len());
    let name = String::from_utf16_lossy(&d.cFileName[..len]);
    if name == "." || name == ".." {
        return None;
    }
    let flags = flags(d.dwFileAttributes, d.dwReserved0);
    let size = if flags.dir { 0 } else { (d.nFileSizeHigh as u64) << 32 | d.nFileSizeLow as u64 };
    Some(Entry { name, flags, size, modified: seconds(d.ftLastWriteTime), created: seconds(d.ftCreationTime) })
}

struct Find(HANDLE);
impl Drop for Find {
    fn drop(&mut self) {
        unsafe {
            let _ = FindClose(self.0);
        }
    }
}

/// Lists a folder given by its absolute path, handing over what it finds in batches. Once `cancelled` is set it stops
/// and hands over nothing more; that is not an error.
pub fn read(path: &str, cancelled: &AtomicBool, mut batch: impl FnMut(Vec<Entry>)) -> std::result::Result<(), ReadError> {
    let dir = long_path(path);
    let pattern = wide(format!(r"{}\*", dir.trim_end_matches('\\')));
    let mut data = WIN32_FIND_DATAW::default();
    let mut limit = FIRST;
    let mut since = Instant::now();
    let found = unsafe { FindFirstFileExW(PCWSTR(pattern.as_ptr()), FindExInfoBasic, &mut data as *mut _ as _, FindExSearchNameMatch, None, FIND_FIRST_EX_LARGE_FETCH) };
    let find = match found {
        Ok(h) => Find(h),
        // The root of an empty drive has not even `.` in it.
        Err(e) if win32(&e) == ERROR_FILE_NOT_FOUND.0 && is_dir(&dir) => return Ok(()),
        Err(e) => return Err(ReadError::of(win32(&e))),
    };
    let mut out = vec![];
    loop {
        if cancelled.load(Relaxed) {
            return Ok(());
        }
        out.extend(entry(&data));
        if out.len() >= limit.0 || (!out.is_empty() && since.elapsed() >= limit.1) {
            batch(std::mem::take(&mut out));
            (limit, since) = (LATER, Instant::now());
        }
        if let Err(e) = unsafe { FindNextFileW(find.0, &mut data) } {
            if win32(&e) != ERROR_NO_MORE_FILES.0 {
                return Err(ReadError::of(win32(&e)));
            }
            break;
        }
    }
    if !out.is_empty() && !cancelled.load(Relaxed) {
        batch(out);
    }
    Ok(())
}

fn is_dir(long: &str) -> bool {
    let a = unsafe { GetFileAttributesW(PCWSTR(wide(long).as_ptr())) };
    a != INVALID_FILE_ATTRIBUTES && a & FILE_ATTRIBUTE_DIRECTORY.0 != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::util::Temp;

    fn all(path: &str) -> std::result::Result<Vec<Vec<Entry>>, ReadError> {
        let mut got = vec![];
        read(path, &AtomicBool::new(false), |b| got.push(b))?;
        Ok(got)
    }

    #[test]
    fn lists_files_and_folders() {
        let t = Temp::new("read");
        t.file("Ảnh chụp.TXT", "hello");
        std::fs::create_dir(t.0.join("folder")).unwrap();
        let hidden = t.file("secret", "");
        unsafe { SetFileAttributesW(PCWSTR(wide(&hidden).as_ptr()), FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_READONLY) }.unwrap();
        let mut v: Vec<Entry> = all(&t.root()).unwrap().concat();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(v.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["folder", "secret", "Ảnh chụp.TXT"]);
        assert!(v[0].flags.dir && v[0].size == 0);
        assert!(v[1].flags.hidden && v[1].flags.readonly && !v[1].flags.dir);
        assert_eq!((v[2].size, v[2].ext()), (5, "txt".into()));
        assert!(v[2].modified > 1_700_000_000 && v[2].created > 1_700_000_000);
        assert!(v.iter().all(|e| !e.flags.link && !e.flags.cloud));
        unsafe { SetFileAttributesW(PCWSTR(wide(&hidden).as_ptr()), FILE_ATTRIBUTE_NORMAL) }.unwrap();
    }
    #[test]
    fn many_come_in_batches_and_none_is_lost() {
        let t = Temp::new("batches");
        for i in 0..450 {
            t.file(&format!("{i}"), "");
        }
        let got = all(&t.root()).unwrap();
        assert!(got.len() >= 2 && got[0].len() <= FIRST.0);
        assert_eq!(got.concat().len(), 450);
    }
    #[test]
    fn stops_when_told() {
        let t = Temp::new("cancel");
        for i in 0..450 {
            t.file(&format!("{i}"), "");
        }
        let stop = AtomicBool::new(false);
        let mut batches = 0;
        read(&t.root(), &stop, |_| {
            batches += 1;
            stop.store(true, Relaxed);
        })
        .unwrap();
        assert_eq!(batches, 1);
    }
    #[test]
    fn paths_longer_than_260() {
        let t = Temp::new("long");
        let deep = t.0.join("a".repeat(150)).join("b".repeat(150));
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("end"), "x").unwrap();
        assert_eq!(all(&deep.to_string_lossy()).unwrap().concat()[0].name, "end");
    }
    #[test]
    fn says_what_went_wrong() {
        let t = Temp::new("errors");
        assert_eq!(all(&t.path("nothing")), Err(ReadError::NotFound));
        assert_eq!(all(&t.path(r"nothing\deeper")), Err(ReadError::NotFound));
        assert!(all(&t.file("a file", "")).is_err());
        assert_eq!(all(&t.root()).map(|v| v.concat().len()), Ok(1));
        std::fs::create_dir(t.0.join("empty")).unwrap();
        assert_eq!(all(&t.path("empty")), Ok(vec![]));
        assert_eq!([5, 21, 53, 2, 1234].map(ReadError::of), [ReadError::Denied, ReadError::NotReady, ReadError::Network, ReadError::NotFound, ReadError::Other(1234)]);
    }
    #[test]
    fn reads_the_attributes() {
        let f = |a: FILE_FLAGS_AND_ATTRIBUTES, tag| flags(a.0, tag);
        assert!(f(FILE_ATTRIBUTE_REPARSE_POINT, 0xA000_0003).link, "junction");
        assert!(f(FILE_ATTRIBUTE_REPARSE_POINT, 0xA000_000C).link, "symbolic link");
        assert!(!f(FILE_ATTRIBUTE_REPARSE_POINT, 0x9000_001A).link, "a cloud file is not a link");
        assert!(f(FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, 0).cloud && f(FILE_ATTRIBUTE_OFFLINE, 0).cloud);
        assert!(f(FILE_ATTRIBUTE_SYSTEM, 0).system);
    }
}
