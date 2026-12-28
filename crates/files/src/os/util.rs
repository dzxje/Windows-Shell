//! Small helpers shared by the other modules.
use std::os::windows::ffi::OsStrExt;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Text as Windows wants it, with the zero at the end.
pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
/// Text of a fixed-size, zero-terminated buffer.
pub fn text(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(buf.len())])
}
/// Take over a string allocated by COM.
pub fn take(p: PWSTR) -> String {
    unsafe {
        if p.is_null() {
            return String::new();
        }
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}
pub fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
pub fn id(h: HWND) -> isize {
    h.0 as isize
}
/// The Windows error number inside an error; other kinds of `HRESULT` are given whole.
pub fn win32(e: &Error) -> u32 {
    let h = e.code().0 as u32;
    if h >> 16 == 0x8007 {
        h & 0xFFFF
    } else {
        h
    }
}
/// An absolute path in the form that may be longer than 260 characters.
pub fn long_path(path: &str) -> String {
    let p = path.replace('/', "\\");
    if p.starts_with(r"\\?\") {
        p
    } else if let Some(share) = p.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{share}")
    } else if p.as_bytes().get(1) == Some(&b':') {
        // `C:` alone would mean the current folder of that drive.
        let root = if p.len() == 2 { "\\" } else { "" };
        format!(r"\\?\{p}{root}")
    } else {
        p
    }
}

/// How a worker thread takes part in COM.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Com {
    /// An apartment of its own, as shell dialogs, menus and handlers want.
    Apartment,
    Shared,
}

/// A named thread with COM ready, which never makes Windows ask for a disk to be put in.
pub fn worker(name: &str, com: Com, f: impl FnOnce() + Send + 'static) -> std::io::Result<JoinHandle<()>> {
    std::thread::Builder::new().name(name.into()).stack_size(1024 * 1024).spawn(move || unsafe {
        let _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS, None);
        let how = if com == Com::Apartment { COINIT_APARTMENTTHREADED } else { COINIT_MULTITHREADED };
        let ready = CoInitializeEx(None, how).is_ok();
        f();
        if ready {
            CoUninitialize();
        }
    })
}

/// Answers on their way to a window: they wait here, and a message without data wakes the window to take them.
/// Nothing is lost track of if the window is gone, since the message carries no pointer.
pub struct Post<T> {
    window: isize,
    message: u32,
    /// What waits, and whether a wake is already on its way.
    waiting: Arc<Mutex<(Vec<T>, bool)>>,
}
impl<T> Clone for Post<T> {
    fn clone(&self) -> Self {
        Post { window: self.window, message: self.message, waiting: self.waiting.clone() }
    }
}
impl<T> Post<T> {
    pub fn new(window: isize, message: u32) -> Post<T> {
        Post { window, message, waiting: Arc::default() }
    }
    pub fn send(&self, value: T) {
        let mut w = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        w.0.push(value);
        if !w.1 {
            // If this fails the next answer tries again.
            w.1 = unsafe { PostMessageW(Some(hwnd(self.window)), self.message, WPARAM(0), LPARAM(0)) }.is_ok();
        }
    }
    /// Everything that has arrived, oldest first. To be called when the message comes.
    pub fn take(&self) -> Vec<T> {
        let mut w = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        w.1 = false;
        std::mem::take(&mut w.0)
    }
}

/// A folder of a test's own under the temporary folder, removed with all in it at the end.
#[cfg(test)]
pub struct Temp(pub std::path::PathBuf);
#[cfg(test)]
impl Temp {
    pub fn new(what: &str) -> Temp {
        use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
        static N: AtomicU32 = AtomicU32::new(0);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("files-test-{what}-{}-{}-{nanos}", std::process::id(), N.fetch_add(1, Relaxed)));
        std::fs::create_dir(&p).unwrap();
        // The temporary folder is often given in its short form, which the shell does not keep.
        let mut b = [0u16; 1024];
        let n = unsafe { windows::Win32::Storage::FileSystem::GetLongPathNameW(PCWSTR(wide(&p).as_ptr()), Some(&mut b)) } as usize;
        assert!(n > 0 && n < b.len());
        Temp(text(&b).into())
    }
    pub fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
    pub fn root(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
    pub fn file(&self, name: &str, content: &str) -> String {
        let p = self.0.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, content).unwrap();
        self.path(name)
    }
}
#[cfg(test)]
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_paths() {
        assert_eq!(long_path(r"C:\a/b"), r"\\?\C:\a\b");
        assert_eq!(long_path("C:"), r"\\?\C:\");
        assert_eq!(long_path(r"\\host\share\x"), r"\\?\UNC\host\share\x");
        assert_eq!(long_path(r"\\?\C:\x"), r"\\?\C:\x");
    }
    #[test]
    fn what_no_window_takes_is_still_freed() {
        // No window has this handle.
        let post = Post::new(-12345, 0x8000);
        let value = Arc::new(());
        post.send(value.clone());
        post.clone().send(value.clone());
        assert_eq!(Arc::strong_count(&value), 3);
        drop(post);
        assert_eq!(Arc::strong_count(&value), 1);
    }
    #[test]
    fn answers_arrive_in_order_and_once() {
        let post = Post::new(-12345, 0x8000);
        post.send(1);
        post.send(2);
        assert_eq!(post.take(), [1, 2]);
        assert!(post.take().is_empty());
    }
}
