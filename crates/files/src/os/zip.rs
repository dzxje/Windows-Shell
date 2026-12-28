//! ZIP files. Nothing that exists is ever written over.
//! (The `tar` that comes with Windows can't be used: it loses every letter outside the system's code page.)
use super::util::wide;
use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::core::*;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::WindowsProgramming::{DosDateTimeToFileTime, FileTimeToDosDateTime};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

#[derive(Debug)]
pub enum ZipError {
    Cancelled,
    /// The items are not all in one folder, or there are none.
    Items,
    /// The archive has an entry that would land outside the new folder.
    Unsafe(String),
    /// The archive is broken, locked with a password or of a kind that is not known.
    Archive(zip::result::ZipError),
    Io(std::io::Error),
}
impl From<std::io::Error> for ZipError {
    fn from(e: std::io::Error) -> ZipError {
        ZipError::Io(e)
    }
}
impl From<zip::result::ZipError> for ZipError {
    fn from(e: zip::result::ZipError) -> ZipError {
        match e {
            zip::result::ZipError::Io(e) => ZipError::Io(e),
            e => ZipError::Archive(e),
        }
    }
}

type Done<T> = std::result::Result<T, ZipError>;

fn go_on(cancelled: &AtomicBool) -> Done<()> {
    if cancelled.load(Relaxed) {
        Err(ZipError::Cancelled)
    } else {
        Ok(())
    }
}

/// Copy everything, looking now and then whether to stop.
fn copy(from: &mut impl Read, to: &mut impl Write, cancelled: &AtomicBool) -> Done<()> {
    let mut b = vec![0u8; 256 * 1024];
    loop {
        go_on(cancelled)?;
        match from.read(&mut b) {
            Ok(0) => return Ok(()),
            Ok(n) => to.write_all(&b[..n])?,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
}

/// ZIP files keep local time, in steps of two seconds.
fn stamp(time: u64) -> Option<DateTime> {
    let (utc, mut local) = (FILETIME { dwLowDateTime: time as u32, dwHighDateTime: (time >> 32) as u32 }, FILETIME::default());
    let (mut date, mut clock) = (0, 0);
    unsafe {
        FileTimeToLocalFileTime(&utc, &mut local).ok()?;
        FileTimeToDosDateTime(&local, &mut date, &mut clock).ok()?;
    }
    DateTime::try_from_msdos(date, clock).ok()
}
fn set_time(file: &File, time: DateTime) {
    use std::os::windows::io::AsRawHandle;
    let (mut local, mut utc) = (FILETIME::default(), FILETIME::default());
    unsafe {
        if DosDateTimeToFileTime(time.datepart(), time.timepart(), &mut local).is_ok() && LocalFileTimeToFileTime(&local, &mut utc).is_ok() {
            // Without it the file only has today's date.
            let _ = SetFileTime(windows::Win32::Foundation::HANDLE(file.as_raw_handle()), None, None, Some(&utc));
        }
    }
}

/// `name.ext`, then `name (2).ext` and so on.
fn numbered(dir: &Path, stem: &str, ext: &str, n: u32) -> PathBuf {
    let number = if n > 1 { format!(" ({n})") } else { String::new() };
    dir.join(format!("{stem}{number}{ext}"))
}
const TRIES: u32 = 10_000;

/// Add a file, or a folder with all it holds. Links to other folders are left out, as they could go round in circles.
fn add(zip: &mut ZipWriter<BufWriter<File>>, path: &Path, name: &str, cancelled: &AtomicBool) -> Done<()> {
    go_on(cancelled)?;
    let about = std::fs::symlink_metadata(path)?;
    if about.file_type().is_symlink() {
        return Ok(());
    }
    let mut how = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).large_file(about.len() >= u32::MAX as u64);
    if let Some(t) = stamp(about.last_write_time()) {
        how = how.last_modified_time(t);
    }
    if about.is_dir() {
        zip.add_directory(format!("{name}/"), how)?;
        for e in std::fs::read_dir(path)? {
            let e = e?;
            add(zip, &e.path(), &format!("{name}/{}", e.file_name().to_string_lossy()), cancelled)?;
        }
        return Ok(());
    }
    let mut from = File::open(path)?;
    zip.start_file(name, how)?;
    copy(&mut from, zip, cancelled)
}

/// Put items of one folder into a new ZIP file at `to`, or beside it under a numbered name. Gives the name used.
pub fn compress(items: &[String], to: &str, cancelled: &AtomicBool) -> Done<String> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let parent = items.first().and_then(|i| Path::new(i).parent()).ok_or(ZipError::Items)?;
    let mut named = vec![];
    for i in items {
        let p = Path::new(i);
        named.push((p, p.file_name().filter(|_| p.parent() == Some(parent)).ok_or(ZipError::Items)?.to_string_lossy()));
    }
    go_on(cancelled)?;
    let to = Path::new(to);
    let dir = to.parent().ok_or(ZipError::Items)?;
    let stem = to.file_stem().ok_or(ZipError::Items)?.to_string_lossy().into_owned();
    let temp = dir.join(format!("~{stem}-{}-{}.partial", std::process::id(), COUNT.fetch_add(1, Relaxed)));
    let file = File::create_new(&temp)?;
    let made = (|| {
        let mut zip = ZipWriter::new(BufWriter::new(file));
        for (path, name) in &named {
            add(&mut zip, path, name, cancelled)?;
        }
        zip.finish()?.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        for n in 1..TRIES {
            let free = numbered(dir, &stem, ".zip", n);
            // Without the flag to replace, this fails if something is there.
            let moved = unsafe { MoveFileExW(PCWSTR(wide(&temp).as_ptr()), PCWSTR(wide(&free).as_ptr()), MOVE_FILE_FLAGS(0)) };
            match moved {
                Ok(()) => return Ok(free.to_string_lossy().into_owned()),
                Err(_) if free.exists() => {}
                Err(e) => return Err(ZipError::Io(std::io::Error::other(e.message()))),
            }
        }
        Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists).into())
    })();
    if made.is_err() {
        // Our own unfinished file.
        let _ = std::fs::remove_file(&temp);
    }
    made
}

/// Whether an entry of an archive stays inside the folder it is unpacked to.
fn safe(entry: &str) -> bool {
    !entry.starts_with(['/', '\\'])
        && !entry.contains(':')
        && entry.split(['/', '\\']).all(|part| {
            // Windows drops dots and spaces at the end, so `.. ` is `..` too.
            part.is_empty() || part == "." || !part.trim_end_matches(['.', ' ']).is_empty()
        })
}

/// Where Windows notes that a file came from the internet.
fn origin(of: &Path) -> PathBuf {
    let mut p = of.as_os_str().to_owned();
    p.push(":Zone.Identifier");
    p.into()
}

/// Unpack into a new folder in `into`, named after the archive, and give its path. If it fails or is cancelled part way,
/// what was unpacked stays in that folder.
pub fn extract(zip: &str, into: &str, cancelled: &AtomicBool) -> Done<String> {
    go_on(cancelled)?;
    let mut from = ZipArchive::new(BufReader::new(File::open(zip)?))?;
    for name in from.file_names() {
        let name = name?;
        if !safe(&name) {
            return Err(ZipError::Unsafe(name.into_owned()));
        }
    }
    // Files out of a downloaded archive are as foreign as the archive: Windows warns before it runs them.
    let foreign = std::fs::read(origin(Path::new(zip))).ok();
    let stem = Path::new(zip).file_stem().ok_or(ZipError::Items)?.to_string_lossy().into_owned();
    let mut n = 1;
    let folder = loop {
        let free = numbered(Path::new(into), &stem, "", n);
        match std::fs::create_dir(&free) {
            Ok(()) => break free,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < TRIES => n += 1,
            Err(e) => return Err(e.into()),
        }
    };
    for i in 0..from.len() {
        go_on(cancelled)?;
        let mut e = from.by_index(i)?;
        let to = folder.join(e.name()?.replace('/', "\\"));
        if e.is_dir() {
            std::fs::create_dir_all(&to)?;
            continue;
        }
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d)?;
        }
        // Two entries of one name: the second must not write over the first.
        let mut file = OpenOptions::new().write(true).create_new(true).share_mode(0).open(&to)?;
        copy(&mut e, &mut file, cancelled)?;
        if let Some(mark) = &foreign {
            // Disks that can't keep the note (FAT) have no such stream. The note counts as a change, so the date comes after it.
            drop(file);
            let _ = std::fs::write(origin(&to), mark);
            file = OpenOptions::new().write(true).open(&to)?;
        }
        if let Some(t) = e.last_modified() {
            set_time(&file, t);
        }
    }
    Ok(folder.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::util::Temp;

    fn go() -> AtomicBool {
        AtomicBool::new(false)
    }
    fn count(t: &Temp) -> usize {
        std::fs::read_dir(&t.0).unwrap().count()
    }

    #[test]
    fn names_that_would_leave_the_folder() {
        for good in ["a", "a/b/c.txt", "./-x", "folder/", "..a/b..", ".hidden"] {
            assert!(safe(good), "{good}");
        }
        for bad in ["/a", r"\a", "C:/a", "a/../b", "..", r"a\..\..\b", ".. /x", ".../x", "a:stream"] {
            assert!(!safe(bad), "{bad}");
        }
    }
    #[test]
    fn packed_and_unpacked_without_writing_over() {
        let t = Temp::new("zip");
        let items = vec![t.file("one.txt", "1"), t.path("folder"), t.file("-dash", "d")];
        t.file(r"folder\two.txt", "22");
        let zip = compress(&items, &t.path("all.zip"), &go()).unwrap();
        assert_eq!(zip, t.path("all.zip"));
        assert_eq!(compress(&items, &zip, &go()).unwrap(), t.path("all (2).zip"));
        let out = extract(&zip, &t.root(), &go()).unwrap();
        assert_eq!(out, t.path("all"));
        for (name, content) in [("one.txt", "1"), (r"folder\two.txt", "22"), ("-dash", "d")] {
            assert_eq!(std::fs::read_to_string(Path::new(&out).join(name)).unwrap(), content);
        }
        assert_eq!(extract(&zip, &t.root(), &go()).unwrap(), t.path("all (2)"));
    }
    /// Names outside the Windows code page, which `tar` lost.
    #[test]
    fn vietnamese_names_survive() {
        let t = Temp::new("zipvn");
        let items = vec![t.file("Tiếng Việt — ổ đĩa.txt", "v")];
        let zip = compress(&items, &t.path("Nén.zip"), &go()).unwrap();
        let out = extract(&zip, &t.root(), &go()).unwrap();
        assert_eq!(std::fs::read_to_string(Path::new(&out).join("Tiếng Việt — ổ đĩa.txt")).unwrap(), "v");
    }
    #[test]
    fn dates_and_the_note_from_the_internet_are_kept() {
        let t = Temp::new("zipmark");
        let a = t.file("a.txt", "a");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(40 * 24 * 3600);
        OpenOptions::new().write(true).open(&a).unwrap().set_modified(old).unwrap();
        let zip = compress(&[a], &t.path("a.zip"), &go()).unwrap();
        std::fs::write(origin(Path::new(&zip)), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
        let out = Path::new(&extract(&zip, &t.root(), &go()).unwrap()).join("a.txt");
        assert!(std::fs::read_to_string(origin(&out)).unwrap().contains("ZoneId=3"));
        let kept = out.metadata().unwrap().modified().unwrap();
        let off = kept.duration_since(old).unwrap_or_else(|e| e.duration());
        assert!(off.as_secs() <= 3600, "{off:?}");
    }
    #[test]
    fn two_entries_of_one_name() {
        let t = Temp::new("ziptwice");
        let zip = t.path("twice.zip");
        let mut w = ZipWriter::new(File::create(&zip).unwrap());
        for name in ["a.txt", "A.txt"] {
            w.start_file(name, SimpleFileOptions::default()).unwrap();
            w.write_all(name.as_bytes()).unwrap();
        }
        w.finish().unwrap();
        assert!(matches!(extract(&zip, &t.root(), &go()), Err(ZipError::Io(_))));
        assert_eq!(std::fs::read_to_string(t.path(r"twice\a.txt")).unwrap(), "a.txt");
    }
    #[test]
    fn an_archive_that_reaches_outside_is_refused() {
        let t = Temp::new("zipbad");
        t.file("outside.txt", "o");
        let zip = t.path("bad.zip");
        let mut w = ZipWriter::new(File::create(&zip).unwrap());
        w.start_file("../new.txt", SimpleFileOptions::default()).unwrap();
        w.finish().unwrap();
        let before = count(&t);
        assert!(matches!(extract(&zip, &t.root(), &go()), Err(ZipError::Unsafe(_))));
        assert_eq!(count(&t), before);
    }
    #[test]
    fn cancelling_and_failing_leave_nothing() {
        let t = Temp::new("zipstop");
        let items = vec![t.file("a", "a")];
        assert!(matches!(compress(&items, &t.path("a.zip"), &AtomicBool::new(true)), Err(ZipError::Cancelled)));
        assert!(matches!(compress(&[t.path("nothing")], &t.path("b.zip"), &go()), Err(ZipError::Io(_))));
        assert!(matches!(compress(&[], &t.path("c.zip"), &go()), Err(ZipError::Items)));
        assert_eq!(count(&t), 1);
    }
}
