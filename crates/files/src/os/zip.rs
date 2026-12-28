//! ZIP files through the `tar` that comes with Windows. Nothing that exists is ever written over.
use super::util::wide;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

#[derive(Debug)]
pub enum ZipError {
    Cancelled,
    /// The items are not all in one folder, or there are none.
    Items,
    /// The archive has an entry that would land outside the new folder.
    Unsafe(String),
    /// What `tar` said.
    Tool(String),
    Io(std::io::Error),
}
impl From<std::io::Error> for ZipError {
    fn from(e: std::io::Error) -> ZipError {
        ZipError::Io(e)
    }
}

fn tar() -> Command {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut c = Command::new(Path::new(&root).join(r"System32\tar.exe"));
    c.creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    c
}

/// Run to the end unless cancelled, and give what was printed.
fn run(mut c: Command, cancelled: &AtomicBool) -> std::result::Result<String, ZipError> {
    if cancelled.load(Relaxed) {
        return Err(ZipError::Cancelled);
    }
    let mut p = c.spawn()?;
    // Read apart: a full pipe would stop the program.
    fn drain(from: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut b = vec![];
            if let Some(mut r) = from {
                let _ = r.read_to_end(&mut b);
            }
            String::from_utf8_lossy(&b).into_owned()
        })
    }
    let (out, err) = (drain(p.stdout.take()), drain(p.stderr.take()));
    let status = loop {
        if let Some(s) = p.try_wait()? {
            break s;
        }
        if cancelled.load(Relaxed) {
            let _ = p.kill();
            let _ = p.wait();
            return Err(ZipError::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if status.success() {
        Ok(out)
    } else {
        Err(ZipError::Tool(err.trim().to_string()))
    }
}

/// `name.ext`, then `name (2).ext` and so on.
fn numbered(dir: &Path, stem: &str, ext: &str, n: u32) -> PathBuf {
    let number = if n > 1 { format!(" ({n})") } else { String::new() };
    dir.join(format!("{stem}{number}{ext}"))
}
const TRIES: u32 = 10_000;

/// Put items of one folder into a new ZIP file at `to`, or beside it under a numbered name. Gives the name used.
pub fn compress(items: &[String], to: &str, cancelled: &AtomicBool) -> std::result::Result<String, ZipError> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let parent = items.first().and_then(|i| Path::new(i).parent()).ok_or(ZipError::Items)?;
    let mut names = vec![];
    for i in items {
        let p = Path::new(i);
        let name = p.file_name().filter(|_| p.parent() == Some(parent)).ok_or(ZipError::Items)?.to_string_lossy().into_owned();
        // `tar` would take these for an option or for an archive to merge.
        names.push(if name.starts_with(['-', '@']) { format!("./{name}") } else { name });
    }
    let to = Path::new(to);
    let dir = to.parent().ok_or(ZipError::Items)?;
    let stem = to.file_stem().ok_or(ZipError::Items)?.to_string_lossy().into_owned();
    // The ending tells `tar` what to make.
    let temp = dir.join(format!("~{stem}-{}-{}.partial.zip", std::process::id(), COUNT.fetch_add(1, Relaxed)));
    if temp.exists() {
        return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists).into());
    }
    let mut c = tar();
    c.args(["-a", "-cf"]).arg(&temp).arg("-C").arg(parent).arg("--").args(&names);
    let made = run(c, cancelled).and_then(|_| {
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
    });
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

/// Unpack into a new folder in `into`, named after the archive, and give its path. If it fails or is cancelled part way,
/// what was unpacked stays in that folder.
pub fn extract(zip: &str, into: &str, cancelled: &AtomicBool) -> std::result::Result<String, ZipError> {
    let mut list = tar();
    list.arg("-tf").arg(zip);
    let entries = run(list, cancelled)?;
    if let Some(bad) = entries.lines().find(|e| !safe(e)) {
        return Err(ZipError::Unsafe(bad.to_string()));
    }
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
    let mut c = tar();
    c.arg("-xf").arg(zip).arg("-C").arg(&folder);
    run(c, cancelled)?;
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
    /// Names outside the Windows code page, which `tar` is known to have had trouble with.
    #[test]
    fn vietnamese_names_survive() {
        let t = Temp::new("zipvn");
        let items = vec![t.file("Tiếng Việt — ổ đĩa.txt", "v")];
        let zip = compress(&items, &t.path("Nén.zip"), &go()).unwrap();
        let out = extract(&zip, &t.root(), &go()).unwrap();
        assert_eq!(std::fs::read_to_string(Path::new(&out).join("Tiếng Việt — ổ đĩa.txt")).unwrap(), "v");
    }
    #[test]
    fn an_archive_that_reaches_outside_is_refused() {
        let t = Temp::new("zipbad");
        t.file("outside.txt", "o");
        t.file(r"inner\x", "x");
        let zip = t.path("bad.zip");
        let mut c = tar();
        // `-P` keeps the `..` in the name.
        c.args(["-a", "-P", "-cf"]).arg(&zip).arg("-C").arg(t.path("inner")).arg("../outside.txt");
        run(c, &go()).unwrap();
        let before = count(&t);
        assert!(matches!(extract(&zip, &t.root(), &go()), Err(ZipError::Unsafe(_))));
        assert_eq!(count(&t), before);
    }
    #[test]
    fn cancelling_and_failing_leave_nothing() {
        let t = Temp::new("zipstop");
        let items = vec![t.file("a", "a")];
        assert!(matches!(compress(&items, &t.path("a.zip"), &AtomicBool::new(true)), Err(ZipError::Cancelled)));
        assert!(matches!(compress(&[t.path("nothing")], &t.path("b.zip"), &go()), Err(ZipError::Tool(_))));
        assert!(matches!(compress(&[], &t.path("c.zip"), &go()), Err(ZipError::Items)));
        assert_eq!(count(&t), 1);
    }
}
