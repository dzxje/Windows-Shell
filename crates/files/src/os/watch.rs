//! Being told when a folder changes. The thread sleeps until Windows has something to say.
use super::read::ReadError;
use super::util::{long_path, wide, win32, worker, Com};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Something in the folder is different; read it again.
    Changed,
    /// The folder is not there any more. Nothing follows.
    Gone,
}

/// Changes that follow each other within this are told as one.
const TOGETHER: Duration = Duration::from_millis(200);

struct Handle(isize);
impl Handle {
    fn get(&self) -> HANDLE {
        HANDLE(self.0 as _)
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.get());
        }
    }
}
fn event() -> Result<Handle> {
    unsafe { CreateEventW(None, true, false, None) }.map(|h| Handle(h.0 as isize))
}

/// Watches until dropped.
pub struct Watcher {
    stop: Arc<Handle>,
    thread: Option<JoinHandle<()>>,
}
impl Drop for Watcher {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(self.stop.get());
        }
        if let Some(t) = self.thread.take() {
            // Dropped from within its own report, it cannot wait for itself.
            if t.thread().id() != std::thread::current().id() {
                let _ = t.join();
            }
        }
    }
}

/// Watches one folder, not those inside it. `tell` is called on the watcher's thread and should only pass the news on.
/// Renaming the watched folder itself is not noticed until something in it changes.
pub fn watch(path: &str, mut tell: impl FnMut(Change) + Send + 'static) -> std::result::Result<Watcher, ReadError> {
    let failed = |e: Error| ReadError::of(win32(&e));
    let path = wide(long_path(path));
    // Shared in every way, so that the folder can still be renamed and deleted.
    let dir = unsafe {
        CreateFileW(PCWSTR(path.as_ptr()), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED, None)
    }
    .map_err(failed)?;
    let dir = Handle(dir.0 as isize);
    let stop = Arc::new(event().map_err(failed)?);
    let done = event().map_err(failed)?;
    let (ready, wait_ready) = std::sync::mpsc::channel();
    let stopping = stop.clone();
    let thread = worker("watch", Com::Shared, move || run(dir, path, stopping, done, ready, &mut tell)).map_err(|e| ReadError::Other(e.raw_os_error().unwrap_or(0) as u32))?;
    let watcher = Watcher { stop, thread: Some(thread) };
    // Once this returns, nothing that happens is missed.
    match wait_ready.recv() {
        Ok(Ok(())) => Ok(watcher),
        Ok(Err(e)) => Err(ReadError::of(e)),
        Err(_) => Err(ReadError::Other(0)),
    }
}

fn run(dir: Handle, path: Vec<u16>, stop: Arc<Handle>, done: Handle, ready: std::sync::mpsc::Sender<std::result::Result<(), u32>>, tell: &mut dyn FnMut(Change)) {
    // Windows asks for a buffer on a four byte boundary, and takes no more than 64 KiB over a network.
    let mut buffer = vec![0u32; 4096];
    let mut io = OVERLAPPED { hEvent: done.get(), ..Default::default() };
    let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_ATTRIBUTES | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_CREATION;
    // The kernel writes into `buffer` and `io` until the request is over, so neither moves before that.
    let mut arm = |io: &mut OVERLAPPED| unsafe { ReadDirectoryChangesW(dir.get(), buffer.as_mut_ptr() as _, buffer.len() as u32 * 4, false, filter, None, Some(io), None) };
    let there = || unsafe { GetFileAttributesW(PCWSTR(path.as_ptr())) } != INVALID_FILE_ATTRIBUTES;
    let first = arm(&mut io);
    let _ = ready.send(first.as_ref().map(|_| ()).map_err(win32));
    if first.is_err() {
        return;
    }
    let mut due: Option<Instant> = None;
    loop {
        let wait = due.map_or(INFINITE, |d| d.saturating_duration_since(Instant::now()).as_millis() as u32);
        let woke = unsafe { WaitForMultipleObjects(&[stop.get(), done.get()], false, wait) };
        if woke == WAIT_TIMEOUT {
            due = None;
            if !there() {
                // The request is still out: take it back before the buffer goes.
                cancel(&dir, &io);
                return tell(Change::Gone);
            }
            tell(Change::Changed);
        } else if woke.0 == WAIT_OBJECT_0.0 + 1 {
            let mut bytes = 0;
            let got = unsafe { GetOverlappedResult(dir.get(), &io, &mut bytes, false) };
            // Too many changes to list is a change all the same.
            let over = got.is_err_and(|e| win32(&e) != ERROR_NOTIFY_ENUM_DIR.0);
            if over || arm(&mut io).is_err() {
                // The folder was deleted, or the drive or network went away.
                return tell(if there() { Change::Changed } else { Change::Gone });
            }
            due.get_or_insert_with(|| Instant::now() + TOGETHER);
        } else {
            return cancel(&dir, &io);
        }
    }
}

fn cancel(dir: &Handle, io: &OVERLAPPED) {
    unsafe {
        let _ = CancelIoEx(dir.get(), Some(io));
        let mut bytes = 0;
        let _ = GetOverlappedResult(dir.get(), io, &mut bytes, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::util::Temp;
    use std::sync::mpsc::{channel, Receiver};

    const PATIENCE: Duration = Duration::from_secs(5);

    fn start(path: &str) -> (Watcher, Receiver<Change>) {
        let (tx, rx) = channel();
        let w = watch(path, move |c| {
            let _ = tx.send(c);
        })
        .unwrap();
        (w, rx)
    }

    #[test]
    fn changes_are_told_together() {
        let t = Temp::new("watch");
        let (w, rx) = start(&t.root());
        for i in 0..20 {
            t.file(&format!("{i}"), "x");
        }
        assert_eq!(rx.recv_timeout(PATIENCE), Ok(Change::Changed));
        std::thread::sleep(TOGETHER * 3);
        assert!(rx.try_iter().count() < 5, "twenty files must not be told twenty times");
        let start = Instant::now();
        drop(w);
        assert!(start.elapsed() < Duration::from_secs(2), "stops at once");
        assert!(rx.recv_timeout(PATIENCE).is_err(), "and the thread is over");
    }
    #[test]
    fn a_deleted_folder_is_gone() {
        let t = Temp::new("gone");
        let dir = t.0.join("watched");
        std::fs::create_dir(&dir).unwrap();
        let (_w, rx) = start(&dir.to_string_lossy());
        std::fs::remove_dir(&dir).unwrap();
        let end = Instant::now() + PATIENCE;
        loop {
            match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(Change::Gone) => break,
                Ok(Change::Changed) => {}
                Err(e) => panic!("never said it was gone: {e}"),
            }
        }
    }
    #[test]
    fn the_folder_can_still_be_renamed() {
        let t = Temp::new("rename");
        let dir = t.0.join("watched");
        std::fs::create_dir(&dir).unwrap();
        let (_w, _rx) = start(&dir.to_string_lossy());
        std::fs::rename(&dir, t.0.join("renamed")).unwrap();
    }
    #[test]
    fn no_folder_no_watcher() {
        let t = Temp::new("nowatch");
        assert_eq!(watch(&t.path("nothing"), |_| {}).err(), Some(ReadError::NotFound));
    }
}
