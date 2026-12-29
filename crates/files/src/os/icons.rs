//! Icons and thumbnails, made on a few threads of their own and kept up to a limit.
use super::util::{wide, worker, Com};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use windows::core::*;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Premultiplied BGRA, top row first.
#[derive(Clone, PartialEq)]
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}
impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}", self.w, self.h)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Size {
    Small,
    Large,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether files of this kind each have an icon of their own, so that the kind does not say which.
pub fn has_own_icon(ext: &str) -> bool {
    matches!(ext.to_ascii_lowercase().as_str(), "exe" | "lnk" | "ico")
}

fn bitmap(b: HBITMAP) -> Option<Pixels> {
    unsafe {
        let mut m = BITMAP::default();
        if GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as _)) == 0 || m.bmWidth <= 0 || m.bmHeight == 0 {
            return None;
        }
        let (w, h) = (m.bmWidth, m.bmHeight.abs());
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bgra = vec![0u8; w as usize * h as usize * 4];
        let dc = GetDC(None);
        let n = GetDIBits(dc, b, 0, h as u32, Some(bgra.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        (n != 0).then_some(Pixels { w: w as u32, h: h as u32, bgra })
    }
}
fn opaque(p: &Pixels) -> bool {
    p.bgra.as_chunks::<4>().0.iter().all(|q| q[3] == 0)
}
/// An icon's pixels, premultiplied, and the icon destroyed.
fn drawn(icon: HICON) -> Option<Pixels> {
    unsafe {
        let mut i = ICONINFO::default();
        let info = GetIconInfo(icon, &mut i);
        let _ = DestroyIcon(icon);
        info.ok()?;
        let color = (!i.hbmColor.is_invalid()).then(|| bitmap(i.hbmColor)).flatten();
        let mask = bitmap(i.hbmMask);
        let _ = DeleteObject(i.hbmColor.into());
        let _ = DeleteObject(i.hbmMask.into());
        let mut p = color?;
        if opaque(&p) {
            // An old icon without alpha: the mask says what is transparent.
            let m = mask?;
            for (q, m) in p.bgra.as_chunks_mut::<4>().0.iter_mut().zip(m.bgra.as_chunks::<4>().0) {
                q[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
        for q in p.bgra.as_chunks_mut::<4>().0 {
            let a = q[3] as u32;
            for c in &mut q[..3] {
                *c = (*c as u32 * a / 255) as u8;
            }
        }
        Some(p)
    }
}
fn shell_icon(name: &str, attributes: FILE_FLAGS_AND_ATTRIBUTES, size: Size, more: SHGFI_FLAGS) -> Option<Pixels> {
    let name = wide(name);
    let mut info = SHFILEINFOW::default();
    let size = if size == Size::Small { SHGFI_SMALLICON } else { SHGFI_LARGEICON };
    // One at a time: when two threads ask first in a new process, Windows gives one of them nothing.
    static ASKING: Mutex<()> = Mutex::new(());
    let ok = {
        let _turn = locked(&ASKING);
        unsafe { SHGetFileInfoW(PCWSTR(name.as_ptr()), attributes, Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | size | more) }
    };
    if ok == 0 || info.hIcon.is_invalid() {
        return None;
    }
    drawn(info.hIcon)
}

/// The icon for a kind of file or for a folder, without touching any file. Each is asked for once. Needs COM.
pub fn type_icon(ext: &str, dir: bool, size: Size) -> Option<Arc<Pixels>> {
    type Kinds = HashMap<(String, bool, Size), Arc<Pixels>>;
    static KINDS: Mutex<Option<Kinds>> = Mutex::new(None);
    let key = (if dir { String::new() } else { ext.to_lowercase() }, dir, size);
    if let Some(p) = locked(&KINDS).get_or_insert_default().get(&key) {
        return Some(p.clone());
    }
    let (name, attributes) = match (dir, key.0.as_str()) {
        (true, _) => ("folder".to_string(), FILE_ATTRIBUTE_DIRECTORY),
        (false, "") => ("file".to_string(), FILE_ATTRIBUTE_NORMAL),
        (false, e) => (format!("file.{e}"), FILE_ATTRIBUTE_NORMAL),
    };
    let p = Arc::new(shell_icon(&name, attributes, size, SHGFI_USEFILEATTRIBUTES)?);
    locked(&KINDS).get_or_insert_default().insert(key, p.clone());
    Some(p)
}

/// The icon a program, shortcut or icon file carries itself. Reads the file, so never for one only in the cloud.
pub fn file_icon(path: &str, size: Size) -> Option<Pixels> {
    shell_icon(path, FILE_FLAGS_AND_ATTRIBUTES(0), size, SHGFI_FLAGS(0))
}

/// Whether reading the file would fetch it from somewhere. Looking at the attributes does not.
fn only_in_cloud(path: &str) -> bool {
    let a = unsafe { GetFileAttributesW(PCWSTR(wide(super::util::long_path(path)).as_ptr())) };
    a == INVALID_FILE_ATTRIBUTES || a & (FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0 | FILE_ATTRIBUTE_RECALL_ON_OPEN.0 | FILE_ATTRIBUTE_OFFLINE.0) != 0
}

/// A picture of what is in the file, at most `px` on its longer side; nothing if Windows has no more than an icon.
/// `cloud` is the flag of the entry. Needs COM.
pub fn thumbnail(path: &str, px: u32, cloud: bool) -> Option<Pixels> {
    if cloud || only_in_cloud(path) {
        return None;
    }
    unsafe {
        let path = wide(path);
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None).ok()?;
        let b = f.GetImage(SIZE { cx: px as i32, cy: px as i32 }, SIIGBF_THUMBNAILONLY).ok()?;
        let p = bitmap(b);
        let _ = DeleteObject(b.into());
        let mut p = p?;
        // A photograph may come without any alpha at all.
        if opaque(&p) {
            p.bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|q| q[3] = 255);
        }
        Some(p)
    }
}

/// Something to make a picture of. `modified` tells a changed file from the one remembered.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Want {
    Kind { ext: String, dir: bool, size: Size },
    Own { path: String, size: Size, cloud: bool, modified: i64 },
    Thumb { path: String, px: u32, cloud: bool, modified: i64 },
}

fn make(want: &Want) -> Option<Arc<Pixels>> {
    match want {
        Want::Kind { ext, dir, size } => type_icon(ext, *dir, *size),
        Want::Own { path, size, cloud, .. } => {
            let own = (!*cloud && !only_in_cloud(path)).then(|| file_icon(path, *size)).flatten();
            own.map(Arc::new).or_else(|| type_icon(&std::path::Path::new(path).extension().unwrap_or_default().to_string_lossy(), false, *size))
        }
        Want::Thumb { path, px, cloud, .. } => thumbnail(path, *px, *cloud).map(Arc::new),
    }
}

/// Pictures used lately, up to a number of bytes; the one unused longest goes first.
struct Lru {
    room: usize,
    used: usize,
    tick: u64,
    kept: HashMap<Want, (u64, Arc<Pixels>)>,
    order: BTreeMap<u64, Want>,
}
impl Lru {
    fn new(room: usize) -> Lru {
        Lru { room, used: 0, tick: 0, kept: HashMap::new(), order: BTreeMap::new() }
    }
    fn get(&mut self, k: &Want) -> Option<Arc<Pixels>> {
        let (at, p) = self.kept.get_mut(k)?;
        self.tick += 1;
        self.order.remove(at);
        *at = self.tick;
        self.order.insert(self.tick, k.clone());
        Some(p.clone())
    }
    fn put(&mut self, k: Want, p: Arc<Pixels>) {
        if p.bgra.len() > self.room {
            return;
        }
        if let Some((at, old)) = self.kept.remove(&k) {
            self.order.remove(&at);
            self.used -= old.bgra.len();
        }
        self.tick += 1;
        self.used += p.bgra.len();
        self.order.insert(self.tick, k.clone());
        self.kept.insert(k, (self.tick, p));
        while self.used > self.room {
            let Some((_, old)) = self.order.pop_first() else { break };
            if let Some((_, p)) = self.kept.remove(&old) {
                self.used -= p.bgra.len();
            }
        }
    }
}

struct State {
    /// The newest is at the end and is made first: it is what the user is looking at.
    queue: Vec<(u64, Want)>,
    running: HashSet<u64>,
    unwanted: HashSet<u64>,
    kept: Lru,
    over: bool,
}
struct Shared {
    state: Mutex<State>,
    news: Condvar,
}

/// The threads that make pictures. Every request has a number, which comes back with the answer.
pub struct Pool(Arc<Shared>);

impl Pool {
    pub const THREADS: usize = 2;
    pub const ROOM: usize = 24 * 1024 * 1024;

    /// `done` is called on a worker thread and should only pass the answer on.
    pub fn new(done: impl Fn(u64, Option<Arc<Pixels>>) + Send + Sync + 'static) -> std::io::Result<Pool> {
        Pool::with(Pool::THREADS, Pool::ROOM, make, done)
    }
    fn with(
        threads: usize,
        room: usize,
        make: impl Fn(&Want) -> Option<Arc<Pixels>> + Send + Sync + 'static,
        done: impl Fn(u64, Option<Arc<Pixels>>) + Send + Sync + 'static,
    ) -> std::io::Result<Pool> {
        let state = State { queue: vec![], running: HashSet::new(), unwanted: HashSet::new(), kept: Lru::new(room), over: false };
        let pool = Pool(Arc::new(Shared { state: Mutex::new(state), news: Condvar::new() }));
        let (make, done) = (Arc::new(make), Arc::new(done));
        for i in 0..threads {
            let (shared, make, done) = (pool.0.clone(), make.clone(), done.clone());
            worker(&format!("pictures {i}"), Com::Apartment, move || loop {
                let mut s = locked(&shared.state);
                while s.queue.is_empty() && !s.over {
                    s = shared.news.wait(s).unwrap_or_else(PoisonError::into_inner);
                }
                if s.over {
                    return;
                }
                let Some((id, want)) = s.queue.pop() else { continue };
                s.running.insert(id);
                drop(s);
                let got = make(&want);
                let mut s = locked(&shared.state);
                s.running.remove(&id);
                if let Some(p) = &got {
                    s.kept.put(want, p.clone());
                }
                let tell = !s.unwanted.remove(&id) && !s.over;
                drop(s);
                if tell {
                    done(id, got);
                }
            })?;
        }
        Ok(pool)
    }
    /// The picture at once if it is remembered; otherwise it is queued and `done` follows.
    pub fn request(&self, id: u64, want: Want) -> Option<Arc<Pixels>> {
        let mut s = locked(&self.0.state);
        if let Some(p) = s.kept.get(&want) {
            return Some(p);
        }
        s.queue.push((id, want));
        drop(s);
        self.0.news.notify_one();
        None
    }
    /// Give up on all requests that are no longer `wanted`, such as those scrolled out of sight.
    pub fn keep(&self, wanted: impl Fn(u64) -> bool) {
        let mut s = locked(&self.0.state);
        s.queue.retain(|(id, _)| wanted(*id));
        let gone: Vec<u64> = s.running.iter().copied().filter(|id| !wanted(*id)).collect();
        s.unwanted.extend(gone);
    }
    pub fn cancel(&self, id: u64) {
        self.keep(|other| other != id);
    }
}
impl Drop for Pool {
    /// Does not wait: a thread may be stuck on a slow file, and it ends once that is over.
    fn drop(&mut self) {
        let mut s = locked(&self.0.state);
        s.over = true;
        s.queue.clear();
        drop(s);
        self.0.news.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::util::Temp;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    const PATIENCE: Duration = Duration::from_secs(20);
    fn kind(ext: &str) -> Want {
        Want::Kind { ext: ext.into(), dir: false, size: Size::Small }
    }
    fn square(side: u32) -> Arc<Pixels> {
        Arc::new(Pixels { w: side, h: side, bgra: vec![0; (side * side * 4) as usize] })
    }

    #[test]
    fn the_cache_stays_within_its_room() {
        let mut l = Lru::new(3 * 400);
        for e in ["a", "b", "c"] {
            l.put(kind(e), square(10));
        }
        assert!(l.get(&kind("a")).is_some());
        l.put(kind("d"), square(10));
        assert!(l.get(&kind("b")).is_none(), "unused longest");
        assert!(l.get(&kind("a")).is_some() && l.get(&kind("c")).is_some() && l.get(&kind("d")).is_some());
        assert_eq!(l.used, 1200);
        l.put(kind("d"), square(10));
        assert_eq!((l.used, l.kept.len(), l.order.len()), (1200, 3, 3));
        l.put(kind("big"), square(100));
        assert!(l.get(&kind("big")).is_none() && l.used == 1200);
    }
    #[test]
    fn newest_first_and_the_unwanted_are_dropped() {
        let (started, starts) = channel();
        let (go, gate) = channel::<()>();
        let gate = Mutex::new(gate);
        let (tx, rx) = channel();
        let pool = Pool::with(
            1,
            1 << 20,
            move |w| {
                let _ = started.send(w.clone());
                let _ = locked(&gate).recv_timeout(PATIENCE);
                Some(square(1))
            },
            move |id, _| {
                let _ = tx.send(id);
            },
        )
        .unwrap();
        assert!(pool.request(1, kind("1")).is_none());
        assert_eq!(starts.recv_timeout(PATIENCE), Ok(kind("1")));
        for i in 2..=5 {
            pool.request(i, kind(&i.to_string()));
        }
        // One in the making and one still waiting.
        pool.cancel(1);
        pool.cancel(3);
        for _ in 0..4 {
            go.send(()).unwrap();
        }
        let got: Vec<u64> = (0..3).map(|_| rx.recv_timeout(PATIENCE).unwrap()).collect();
        assert_eq!(got, [5, 4, 2]);
        assert!(pool.request(6, kind("5")).is_some(), "remembered");
    }
    #[test]
    fn icons_by_kind_and_by_file() {
        let t = Temp::new("icons");
        let notepad = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\notepad.exe");
        let (tx, rx) = channel();
        let pool = Pool::new(move |id, p| {
            let _ = tx.send((id, p));
        })
        .unwrap();
        pool.request(1, Want::Kind { ext: "txt".into(), dir: false, size: Size::Small });
        pool.request(2, Want::Kind { ext: String::new(), dir: true, size: Size::Large });
        pool.request(3, Want::Own { path: notepad.to_string_lossy().into_owned(), size: Size::Large, cloud: false, modified: 0 });
        // A cloud file gets the icon of its kind: this one does not even exist.
        pool.request(4, Want::Own { path: t.path("away.exe"), size: Size::Small, cloud: true, modified: 0 });
        for _ in 0..4 {
            let (id, p) = rx.recv_timeout(PATIENCE).unwrap();
            let p = p.unwrap_or_else(|| panic!("no icon for request {id}"));
            assert_eq!(p.bgra.len(), (p.w * p.h * 4) as usize);
            assert!(p.bgra.as_chunks::<4>().0.iter().any(|q| q[3] > 0), "request {id} is blank");
            assert!(p.bgra.as_chunks::<4>().0.iter().all(|q| q[..3].iter().all(|c| *c <= q[3])), "request {id} is not premultiplied");
        }
    }
    #[test]
    fn a_picture_has_a_thumbnail_unless_it_is_away() {
        let t = Temp::new("thumb");
        // A 64 by 32 bitmap, all one colour.
        let (w, h) = (64u32, 32u32);
        let mut b = b"BM".to_vec();
        for v in [54 + w * h * 4, 0, 54, 40, w, h] {
            b.extend(v.to_le_bytes());
        }
        b.extend([1, 0, 32, 0]);
        b.extend([0; 24]);
        b.extend([10, 120, 200, 255].repeat((w * h) as usize));
        let path = t.path("a.bmp");
        std::fs::write(&path, b).unwrap();
        worker("test", Com::Apartment, move || {
            assert_eq!(thumbnail(&path, 64, true), None);
            let p = thumbnail(&path, 64, false).expect("a thumbnail of a bitmap");
            assert!(p.w <= 64 && p.h <= 64 && p.w >= p.h);
            assert_eq!(p.bgra[3], 255);
        })
        .unwrap()
        .join()
        .unwrap();
    }
}
