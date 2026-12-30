//! The windows of the desktop and what happens in them. Nothing of the state is borrowed while the shell of Windows works, since
//! its menus and questions bring messages of their own.
use crate::grid::{arrange, next, shift, Cell, Grid, Way};
use crate::items::{held, picture, Folder, Id, Item, Picked};
use crate::wall::{load, paper, Paper, Wall};
use crate::{drop, items};
use smooth_platform::util::{self, hwnd, id};
use smooth_platform::{one, taskbar};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::{DrawShadowText, EM_SETSEL, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = smooth_platform::own::DESKTOP;
/// A worker has sent something.
const NEWS: u32 = WM_APP + 1;
/// Something in the folder changed.
const CHANGED: u32 = WM_APP + 2;
const RELOAD: usize = 1;
const REBUILD: usize = 2;
/// Icons as large as on the desktop of Windows, in units of 1/96 inch.
const ICON: f32 = 48.0;

type Place = (i32, i32, i32, i32);

struct Screen {
    window: isize,
    at: Place,
    scale: f32,
    grid: Grid,
    wall: Option<Wall>,
    font: HFONT,
}
impl Drop for Screen {
    fn drop(&mut self) {
        drop::revoke(self.window);
        unsafe {
            let _ = DestroyWindow(hwnd(self.window));
            let _ = DeleteObject(self.font.into());
        }
    }
}

struct Bitmap(HBITMAP, i32, i32);
// Belongs to the process, and to one thread at a time.
unsafe impl Send for Bitmap {}
impl Bitmap {
    fn new(b: HBITMAP) -> Bitmap {
        let mut about = BITMAP::default();
        unsafe { GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut about as *mut _ as _)) };
        Bitmap(b, about.bmWidth, about.bmHeight.abs())
    }
}
impl Drop for Bitmap {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

struct Shown {
    item: Item,
    cell: Cell,
    picture: Option<Bitmap>,
    selected: bool,
}

/// The mouse went down on an icon.
struct Press {
    index: usize,
    at: (i32, i32),
    /// It was selected already, among others perhaps. They stay so if it is dragged.
    was: bool,
}
struct Band {
    screen: usize,
    from: (i32, i32),
    to: (i32, i32),
    /// Those that were selected before, while Ctrl is held.
    kept: Vec<usize>,
}

struct Desk {
    folder: Rc<Folder>,
    screens: Vec<Screen>,
    shown: Vec<Shown>,
    kept: BTreeMap<String, Cell>,
    paper: Paper,
    focus: Option<usize>,
    hover: Option<usize>,
    lit: Option<usize>,
    press: Option<Press>,
    band: Option<Band>,
    /// The field for a new name, and what gets it.
    edit: Option<(isize, String)>,
    /// Where something new was let go just now.
    coming: Option<(Cell, Instant)>,
    /// The icon by which our own are being dragged.
    held: Option<Cell>,
    work: Sender<Work>,
    news: Receiver<News>,
    typed: (String, Instant),
    arrow: Arrow,
}

enum Work {
    /// The wallpaper for these screens.
    Paper(Vec<Place>),
    Picture(String, i32),
}
enum News {
    Paper(Paper, Vec<Option<Wall>>),
    Picture(String, Bitmap),
}

/// Hears of the window of the first screen.
type Main = Box<dyn Fn(isize)>;
thread_local!(static MAIN: RefCell<Option<Main>> = const { RefCell::new(None) });
thread_local!(static DESK: RefCell<Option<Desk>> = const { RefCell::new(None) });
fn with<T>(f: impl FnOnce(&mut Desk) -> T) -> Option<T> {
    DESK.with(|d| d.try_borrow_mut().ok().and_then(|mut d| d.as_mut().map(f)))
}

fn home() -> PathBuf {
    util::data_dir().join("desktop")
}
/// Another folder in place of the desktop, for tests.
fn instead() -> Option<PathBuf> {
    util::var("DESKTOP").map(PathBuf::from)
}

fn serve(jobs: Receiver<Work>, out: Sender<News>, window: isize) {
    let tell = |n| {
        if out.send(n).is_ok() {
            let _ = unsafe { PostMessageW(Some(hwnd(window)), NEWS, WPARAM(0), LPARAM(0)) };
        }
    };
    for job in jobs {
        match job {
            Work::Paper(screens) => {
                let p = paper(&screens);
                let all = together(&screens);
                let walls = screens.iter().enumerate().map(|(i, s)| load(&home(), &p, i, *s, all)).collect();
                tell(News::Paper(p, walls));
            }
            Work::Picture(key, size) => {
                if let Some(b) = picture(&key, size) {
                    tell(News::Picture(key, Bitmap::new(b)));
                }
            }
        }
        util::give_back();
    }
}
fn together(all: &[Place]) -> Place {
    let l = all.iter().map(|s| s.0).min().unwrap_or(0);
    let t = all.iter().map(|s| s.1).min().unwrap_or(0);
    let r = all.iter().map(|s| s.0 + s.2).max().unwrap_or(0);
    let b = all.iter().map(|s| s.1 + s.3).max().unwrap_or(0);
    (l, t, r - l, b - t)
}

/// Tells a window when something comes to or goes from these folders, until the event is set.
fn watch(dirs: Vec<PathBuf>, window: isize, stop: isize) {
    unsafe {
        let mut all = vec![HANDLE(stop as _)];
        for d in dirs {
            let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_ATTRIBUTES | FILE_NOTIFY_CHANGE_LAST_WRITE;
            all.extend(FindFirstChangeNotificationW(&HSTRING::from(d.as_os_str()), false, what).ok().filter(|h| !h.is_invalid()));
        }
        loop {
            let n = WaitForMultipleObjects(&all, false, INFINITE).0 as usize;
            if n == 0 || n >= all.len() {
                break;
            }
            let _ = PostMessageW(Some(hwnd(window)), CHANGED, WPARAM(0), LPARAM(0));
            if FindNextChangeNotification(all[n]).is_err() {
                break;
            }
        }
        for h in &all[1..] {
            let _ = FindCloseChangeNotification(*h);
        }
        let _ = CloseHandle(all[0]);
    }
}
fn folders() -> Vec<PathBuf> {
    if let Some(d) = instead() {
        return vec![d];
    }
    [&FOLDERID_Desktop, &FOLDERID_PublicDesktop].into_iter().filter_map(|f| unsafe { SHGetKnownFolderPath(f, KF_FLAG_DEFAULT, None) }.ok()).map(|p| util::take(p).into()).collect()
}

impl Desk {
    fn screen_of(&self, window: isize) -> Option<usize> {
        self.screens.iter().position(|s| s.window == window)
    }
    fn place(&self, i: usize) -> Option<(usize, RECT)> {
        let c = self.shown.get(i)?.cell;
        let (l, t, r, b) = self.screens.get(c.screen)?.grid.rect(c);
        Some((c.screen, RECT { left: l, top: t, right: r, bottom: b }))
    }
    fn hit(&self, screen: usize, x: i32, y: i32) -> Option<usize> {
        (0..self.shown.len()).rev().find(|i| self.place(*i).is_some_and(|(s, r)| s == screen && x >= r.left + 4 && x < r.right - 4 && y >= r.top + 2 && y < r.bottom - 2))
    }
    fn stale(&self, i: usize) {
        if let Some((s, r)) = self.place(i) {
            let _ = unsafe { InvalidateRect(Some(hwnd(self.screens[s].window)), Some(&r), false) };
        }
    }
    fn all_stale(&self) {
        for s in &self.screens {
            let _ = unsafe { InvalidateRect(Some(hwnd(s.window)), None, false) };
        }
    }
    /// Selects exactly those for which it is true.
    fn select(&mut self, f: impl Fn(usize) -> bool) {
        for i in 0..self.shown.len() {
            let on = f(i);
            if self.shown[i].selected != on {
                self.shown[i].selected = on;
                self.stale(i);
            }
        }
    }
    fn go(&mut self, to: Option<usize>) {
        let was = std::mem::replace(&mut self.focus, to);
        for i in [was, to].into_iter().flatten() {
            self.stale(i);
        }
    }
    fn swap(&mut self, what: impl Fn(&mut Desk) -> &mut Option<usize>, to: Option<usize>) {
        let was = std::mem::replace(what(self), to);
        if was != to {
            for i in [was, to].into_iter().flatten() {
                self.stale(i);
            }
        }
    }
    fn chosen(&self) -> Vec<Id> {
        self.shown.iter().filter(|s| s.selected).map(|s| s.item.id.clone()).collect()
    }

    fn grids(&self) -> Vec<Grid> {
        self.screens.iter().map(|s| s.grid).collect()
    }
    fn keep(&self) {
        let _ = smooth_core::store::save(&home().join("places.json"), &self.kept);
    }
    /// Gives what is there its places, and asks for the pictures that are missing.
    fn settle(&mut self) {
        let grids = self.grids();
        let places = arrange(&grids, 0, self.shown.iter().map(|s| s.item.key.as_str()), &self.kept);
        for s in &mut self.shown {
            s.cell = places[&s.item.key];
            let size = grids_icon(self.screens.get(s.cell.screen).map_or(1.0, |c| c.scale));
            if s.picture.as_ref().is_none_or(|p| p.1.max(p.2) > size || p.1.max(p.2) < size.min(48)) {
                let _ = self.work.send(Work::Picture(s.item.key.clone(), size));
            }
        }
        // Whatever is only away for a moment keeps its place, but not for ever.
        if self.kept.len() > 1000 {
            self.kept.clear();
        }
        if places.iter().any(|(k, c)| self.kept.get(k) != Some(c)) {
            self.kept.extend(places);
            self.keep();
        }
        self.all_stale();
    }
    /// What the folder holds now.
    fn take(&mut self, now: Vec<Item>) {
        let mut old: BTreeMap<String, Shown> = self.shown.drain(..).map(|s| (s.item.key.clone(), s)).collect();
        let focus = self.focus.take();
        // Something new that was let go on the desktop comes to lie where the pointer was.
        let grids = self.grids();
        if let Some((cell, _)) = self.coming.take_if(|c| c.1.elapsed() < Duration::from_secs(20)) {
            let new: Vec<&Item> = now.iter().filter(|i| !old.contains_key(&i.key)).collect();
            if new.is_empty() {
                self.coming = Some((cell, Instant::now()));
            }
            // Only what is there now takes up room: the place of something renamed is free again.
            let mut places: BTreeMap<String, Cell> = now.iter().filter_map(|i| Some((i.key.clone(), *self.kept.get(&i.key)?))).collect();
            let names: Vec<String> = new.iter().map(|i| i.key.clone()).collect();
            places.extend(names.iter().map(|n| (n.clone(), cell)));
            shift(&grids, &mut places, &names, cell, cell);
            self.kept.extend(places);
        }
        for item in now {
            let was = old.remove(&item.key);
            let (picture, selected) = was.map_or((None, false), |w| (w.picture, w.selected));
            self.shown.push(Shown { cell: Cell::default(), picture, selected, item });
        }
        self.focus = focus.filter(|f| *f < self.shown.len());
        (self.hover, self.lit, self.press, self.band) = (None, None, None, None);
        self.settle();
    }

    fn paint(&self, window: isize) {
        unsafe {
            let h = hwnd(window);
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let r = ps.rcPaint;
            let (w, t) = (r.right - r.left, r.bottom - r.top);
            if let Some(n) = self.screen_of(window).filter(|_| w > 0 && t > 0) {
                // Beside the screen first, so that nothing flickers. It is given back at once.
                let mem = CreateCompatibleDC(Some(dc));
                let page = CreateCompatibleBitmap(dc, w, t);
                let old = SelectObject(mem, page.into());
                let _ = SetViewportOrgEx(mem, -r.left, -r.top, None);
                self.draw(mem, n, &r);
                let _ = SetViewportOrgEx(mem, 0, 0, None);
                let _ = BitBlt(dc, r.left, r.top, w, t, Some(mem), 0, 0, SRCCOPY);
                SelectObject(mem, old);
                let _ = DeleteObject(page.into());
                let _ = DeleteDC(mem);
            }
            let _ = EndPaint(h, &ps);
        }
    }
    unsafe fn draw(&self, dc: HDC, n: usize, r: &RECT) {
        unsafe {
            let s = &self.screens[n];
            let from = CreateCompatibleDC(Some(dc));
            match &s.wall {
                Some(wall) => {
                    let old = SelectObject(from, wall.bitmap().into());
                    let _ = BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(from), r.left, r.top, SRCCOPY);
                    SelectObject(from, old);
                }
                None => {
                    let b = CreateSolidBrush(COLORREF(self.paper.colour & 0xffffff));
                    FillRect(dc, r, b);
                    let _ = DeleteObject(b.into());
                }
            }
            let accent = GetSysColor(COLOR_HIGHLIGHT);
            let old = SelectObject(dc, s.font.into());
            SetBkMode(dc, TRANSPARENT);
            let px = |v: f32| (v * s.scale).round() as i32;
            for (i, one) in self.shown.iter().enumerate() {
                let Some((at, c)) = self.place(i) else { continue };
                if at != n || c.right <= r.left || c.left >= r.right || c.bottom <= r.top || c.top >= r.bottom {
                    continue;
                }
                let area = RECT { left: c.left + 3, top: c.top + 1, right: c.right - 3, bottom: c.bottom - 1 };
                if one.selected || self.lit == Some(i) {
                    shade(dc, &area, accent, 110);
                } else if self.hover == Some(i) {
                    shade(dc, &area, 0xffffff, 40);
                }
                if self.focus == Some(i) && self.shown.iter().any(|s| s.selected) {
                    let b = CreateSolidBrush(COLORREF(accent));
                    FrameRect(dc, &area, b);
                    let _ = DeleteObject(b.into());
                }
                let size = grids_icon(s.scale);
                if let Some(p) = &one.picture {
                    let old = SelectObject(from, p.0.into());
                    let (x, y) = (c.left + (c.right - c.left - p.1) / 2, c.top + px(6.0) + (size - p.2) / 2);
                    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: if one.item.hidden { 128 } else { 255 }, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
                    let _ = AlphaBlend(dc, x, y, p.1, p.2, from, 0, 0, p.1, p.2, blend);
                    SelectObject(from, old);
                }
                if one.item.link {
                    let small = px(16.0);
                    let _ = DrawIconEx(dc, c.left + (c.right - c.left - size) / 2, c.top + px(6.0) + size - small, self.arrow.0, small, small, 0, None, DI_NORMAL);
                }
                let text: Vec<u16> = one.item.name.encode_utf16().collect();
                let t = RECT { left: c.left + 4, top: c.top + px(6.0) + size + px(4.0), right: c.right - 4, bottom: c.bottom - px(3.0) };
                let how = DT_CENTER | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX | DT_EDITCONTROL;
                if !text.is_empty() && self.edit.as_ref().is_none_or(|e| e.1 != one.item.key) {
                    DrawShadowText(dc, &text, &t, how.0, COLORREF(0xffffff), COLORREF(0), px(1.0).max(1), px(1.0).max(1));
                }
            }
            if let Some(b) = self.band.as_ref().filter(|b| b.screen == n) {
                let q = band(b);
                shade(dc, &q, accent, 70);
                let edge = CreateSolidBrush(COLORREF(accent));
                FrameRect(dc, &q, edge);
                let _ = DeleteObject(edge.into());
            }
            SelectObject(dc, old);
            let _ = DeleteDC(from);
        }
    }
}

fn grids_icon(scale: f32) -> i32 {
    (ICON * scale).round() as i32
}
fn band(b: &Band) -> RECT {
    RECT { left: b.from.0.min(b.to.0), top: b.from.1.min(b.to.1), right: b.from.0.max(b.to.0) + 1, bottom: b.from.1.max(b.to.1) + 1 }
}
/// Lays a colour (`0x00BBGGRR`) over an area.
unsafe fn shade(dc: HDC, r: &RECT, colour: u32, how: u8) {
    unsafe {
        let one = CreateCompatibleDC(Some(dc));
        let bit = CreateCompatibleBitmap(dc, 1, 1);
        let old = SelectObject(one, bit.into());
        SetPixel(one, 0, 0, COLORREF(colour));
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: how, ..Default::default() };
        let _ = AlphaBlend(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, one, 0, 0, 1, 1, blend);
        SelectObject(one, old);
        let _ = DeleteObject(bit.into());
        let _ = DeleteDC(one);
    }
}
/// The arrow of a shortcut.
struct Arrow(HICON);
impl Arrow {
    fn new() -> Arrow {
        let mut i = SHSTOCKICONINFO { cbSize: size_of::<SHSTOCKICONINFO>() as u32, ..Default::default() };
        let _ = unsafe { SHGetStockIconInfo(SIID_LINK, SHGSI_ICON | SHGSI_SMALLICON, &mut i) };
        Arrow(i.hIcon)
    }
}
impl Drop for Arrow {
    fn drop(&mut self) {
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

fn font(scale: f32) -> HFONT {
    unsafe {
        let mut f = LOGFONTW::default();
        let got = SystemParametersInfoForDpi(SPI_GETICONTITLELOGFONT.0, size_of::<LOGFONTW>() as u32, Some(&mut f as *mut _ as _), 0, (scale * 96.0).round() as u32);
        if got.is_err() {
            f.lfHeight = -(12.0 * scale) as i32;
        }
        // Coloured edges would be wrong on a picture.
        f.lfQuality = ANTIALIASED_QUALITY;
        CreateFontIndirectW(&f)
    }
}

/// A window for every screen, the first one first.
fn screens() -> Result<Vec<Screen>> {
    let mut all = util::monitors();
    all.sort_by_key(|m| (!m.primary, m.x, m.y));
    let module = unsafe { GetModuleHandleW(None)? }.into();
    all.into_iter()
        .map(|m| unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("Windows Shell"), WS_POPUP | WS_CLIPCHILDREN, m.x, m.y, m.w, m.h, None, None, Some(module), None)?;
            let work = taskbar::work_area(m.id).unwrap_or((m.x, m.y, m.x + m.w, m.y + m.h));
            let grid = Grid::new((work.0 - m.x, work.1 - m.y, work.2 - m.x, work.3 - m.y), m.scale);
            let _ = drop::register(id(h));
            Ok(Screen { window: id(h), at: (m.x, m.y, m.w, m.h), scale: m.scale, grid, wall: None, font: font(m.scale) })
        })
        .collect()
}
/// Nothing may be borrowed: the windows are painted while this runs.
fn show() {
    let all: Vec<isize> = with(|d| d.screens.iter().map(|s| s.window).collect()).unwrap_or_default();
    if let Some(first) = all.first() {
        MAIN.with_borrow(|m| m.iter().for_each(|m| m(*first)));
    }
    for w in all {
        unsafe {
            let _ = SetWindowPos(hwnd(w), Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

/// Screens, scale or the wallpaper changed. `all`: new windows in any case.
fn rebuild(all: bool) {
    let Ok(new) = screens() else { return };
    let old = with(|d| {
        let same = d.screens.len() == new.len() && d.screens.iter().zip(&new).all(|(a, b)| a.at == b.at && a.scale == b.scale && a.grid == b.grid);
        let _ = d.work.send(Work::Paper(new.iter().map(|s| s.at).collect()));
        if same && !all {
            return new;
        }
        let old = std::mem::replace(&mut d.screens, new);
        d.settle();
        old
    });
    // Their windows are destroyed, which brings messages, while nothing is borrowed.
    // And there can be only one desktop, so the old one has to go before the new one is shown.
    std::mem::drop(old);
    show();
}
/// Hears from the workers; never shown.
static HOST: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

fn reload() {
    if let Some(f) = with(|d| d.folder.clone()) {
        let now = f.list();
        with(|d| d.take(now));
    }
}

fn news() {
    with(|d| {
        while let Ok(n) = d.news.try_recv() {
            match n {
                News::Paper(p, walls) => {
                    d.paper = p;
                    for (s, w) in d.screens.iter_mut().zip(walls) {
                        s.wall = w;
                    }
                    d.all_stale();
                }
                News::Picture(key, b) => {
                    if let Some(i) = d.shown.iter().position(|s| s.item.key == key) {
                        d.shown[i].picture = Some(b);
                        d.stale(i);
                    }
                }
            }
        }
    });
}

// For what is dropped.

pub(crate) fn dragging() -> bool {
    with(|d| d.held.is_some()).unwrap_or(false)
}
/// The item at a point of the desktop that takes what is dropped on it, unless it is being dragged itself.
pub(crate) fn droppable(window: isize, x: i32, y: i32) -> Option<String> {
    with(|d| {
        let n = d.screen_of(window)?;
        let i = d.hit(n, x - d.screens[n].at.0, y - d.screens[n].at.1)?;
        let s = &d.shown[i];
        (s.item.droppable && !(d.held.is_some() && s.selected)).then(|| s.item.key.clone())
    })
    .flatten()
}
pub(crate) fn lit(key: Option<&str>) {
    with(|d| {
        let i = key.and_then(|k| d.shown.iter().position(|s| s.item.key == k));
        d.swap(|d| &mut d.lit, i);
    });
}
pub(crate) fn target(window: isize, key: Option<&str>) -> Result<IDropTarget> {
    let Some((folder, item)) = with(|d| (d.folder.clone(), key.and_then(|k| d.shown.iter().find(|s| s.item.key == k)).map(|s| s.item.id.clone()))) else { return Err(E_FAIL.into()) };
    match (key, item) {
        (None, _) => folder.background(window),
        (_, Some(i)) => folder.object(window, &[i.get()]),
        _ => Err(E_FAIL.into()),
    }
}
/// New files are about to come and belong here.
pub(crate) fn coming(window: isize, x: i32, y: i32) {
    with(|d| {
        if let Some(n) = d.screen_of(window) {
            let s = &d.screens[n];
            d.coming = Some((s.grid.at(n, x - s.at.0, y - s.at.1), Instant::now()));
        }
    });
}
/// Our own icons were let go on the empty desktop.
pub(crate) fn moved(window: isize, x: i32, y: i32) {
    with(|d| {
        let (Some(n), Some(held)) = (d.screen_of(window), d.held) else { return };
        let to = d.screens[n].grid.at(n, x - d.screens[n].at.0, y - d.screens[n].at.1);
        let names: Vec<String> = d.shown.iter().filter(|s| s.selected).map(|s| s.item.key.clone()).collect();
        let mut places: BTreeMap<String, Cell> = d.shown.iter().map(|s| (s.item.key.clone(), s.cell)).collect();
        shift(&d.grids(), &mut places, &names, held, to);
        d.kept.extend(places);
        d.keep();
        d.settle();
    });
}

// What the user does.

fn ids(all: &[Id]) -> Vec<*const ITEMIDLIST> {
    all.iter().map(|i| i.get()).collect()
}
/// What a command of the shell does with the selected items, or with the desktop.
fn act(window: isize, what: Option<&str>, on_items: bool) {
    let Some((folder, all)) = with(|d| (d.folder.clone(), if on_items { d.chosen() } else { vec![] })) else { return };
    if on_items && all.is_empty() {
        return;
    }
    let all_at_once = what.is_some() || all.is_empty();
    if all_at_once {
        let _ = folder.act(window, &ids(&all), what);
    } else {
        // Each has a program of its own.
        for i in &all {
            let _ = folder.act(window, &[i.get()], None);
        }
    }
}
fn menu(window: isize, x: i32, y: i32, on_items: bool) {
    let Some((folder, all)) = with(|d| (d.folder.clone(), if on_items { d.chosen() } else { vec![] })) else { return };
    match folder.menu(window, &ids(&all), x, y) {
        Ok(Picked::Rename) => rename(),
        Ok(Picked::Refresh) => {
            reload();
            rebuild(true);
        }
        Ok(Picked::Arrange) => {
            with(|d| {
                d.kept.clear();
                d.settle();
            });
        }
        _ => {}
    }
}
fn drag(window: isize) {
    let Some((folder, all)) = with(|d| (d.folder.clone(), d.chosen())) else { return };
    if let Ok(data) = folder.object::<IDataObject>(window, &ids(&all)) {
        // Returns when they are let go.
        let _ = unsafe { SHDoDragDrop(Some(hwnd(window)), &data, None::<&IDropSource>, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK) };
    }
    with(|d| d.held = None);
}

/// Opens a field over the name of the icon with the focus.
fn rename() {
    let asked = with(|d| {
        let i = d.focus.filter(|i| d.shown.get(*i).is_some_and(|s| s.selected)).or_else(|| d.shown.iter().position(|s| s.selected))?;
        let (n, r) = d.place(i)?;
        let s = &d.screens[n];
        let top = r.top + (6.0 * s.scale) as i32 + grids_icon(s.scale) + (3.0 * s.scale) as i32;
        Some((d.folder.clone(), d.shown[i].item.id.clone(), d.shown[i].item.key.clone(), d.shown[i].item.folder, s.window, RECT { top, ..r }, s.font))
    })
    .flatten();
    let Some((folder, item, key, is_folder, window, r, font)) = asked else { return };
    if !folder.may_rename(&item) {
        return;
    }
    let name = folder.editable(&item);
    unsafe {
        let style = WS_CHILD | WS_VISIBLE | WS_BORDER | WINDOW_STYLE((ES_CENTER | ES_AUTOHSCROLL) as u32);
        let Ok(e) = CreateWindowExW(Default::default(), w!("EDIT"), &HSTRING::from(&name), style, r.left, r.top, r.right - r.left, (r.bottom - r.top) * 2 / 3, Some(hwnd(window)), None, None, None)
        else {
            return;
        };
        SendMessageW(e, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
        // Without the end that says what kind of file it is.
        let stem = if is_folder { None } else { name.rfind('.').filter(|p| *p > 0) }.map_or(name.as_str(), |p| &name[..p]);
        SendMessageW(e, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(stem.encode_utf16().count() as isize)));
        with(|d| {
            d.edit = Some((id(e), key));
            d.all_stale();
        });
        let _ = SetFocus(Some(e));
    }
}
/// Closes that field, and gives the new name if that is wanted.
fn named(yes: bool) {
    let Some((e, key)) = with(|d| d.edit.take()).flatten() else { return };
    let mut b = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd(e), &mut b) }.max(0) as usize;
    let name = String::from_utf16_lossy(&b[..n]);
    let _ = unsafe { DestroyWindow(hwnd(e)) };
    let got = with(|d| {
        d.all_stale();
        let i = d.shown.iter().position(|s| s.item.key == key)?;
        Some((d.folder.clone(), d.shown[i].item.id.clone(), d.shown[i].cell, d.screens.first()?.window))
    })
    .flatten();
    let Some((folder, item, cell, window)) = got.filter(|_| yes) else { return };
    if name.trim().is_empty() || name == folder.editable(&item) {
        return;
    }
    // Under its new name it is to stay where it is.
    with(|d| d.coming = Some((cell, Instant::now())));
    if folder.rename(window, &item, name.trim()).is_err() {
        with(|d| d.coming = None);
    }
}

fn key(window: isize, k: VIRTUAL_KEY) {
    let (ctrl, shift) = (held(VK_CONTROL), held(VK_SHIFT));
    let way = match k {
        VK_LEFT => Some(Way::Left),
        VK_RIGHT => Some(Way::Right),
        VK_UP => Some(Way::Up),
        VK_DOWN => Some(Way::Down),
        _ => None,
    };
    if let Some(way) = way {
        with(|d| {
            let cells: Vec<Cell> = d.shown.iter().map(|s| s.cell).collect();
            let to = match d.focus {
                Some(f) => next(&cells, f, way).unwrap_or(f),
                None => 0,
            };
            if to < d.shown.len() {
                if !ctrl {
                    let was: Vec<bool> = d.shown.iter().map(|s| s.selected).collect();
                    d.select(|i| i == to || shift && was[i]);
                }
                d.go(Some(to));
            }
        });
        return;
    }
    match (k, ctrl) {
        (VK_RETURN, _) => act(window, None, true),
        (VK_DELETE, _) => act(window, Some("delete"), true),
        (VK_F2, _) => rename(),
        (VK_F5, _) => {
            reload();
            rebuild(true);
        }
        (VK_SPACE, true) => {
            with(|d| {
                if let Some(f) = d.focus.filter(|f| *f < d.shown.len()) {
                    d.shown[f].selected ^= true;
                    d.stale(f);
                }
            });
        }
        (VK_ESCAPE, _) => {
            with(|d| d.select(|_| false));
        }
        (VK_A, true) => {
            with(|d| d.select(|_| true));
        }
        (VK_C, true) => act(window, Some("copy"), true),
        (VK_X, true) => act(window, Some("cut"), true),
        (VK_V, true) => act(window, Some("paste"), false),
        (VK_Z, true) => act(window, Some("undo"), false),
        _ => {}
    }
}
/// Typing goes to the next icon that begins so.
fn typed(c: char) {
    if c.is_control() || c == ' ' && with(|d| d.typed.1.elapsed() > Duration::from_secs(1)) == Some(true) {
        return;
    }
    with(|d| {
        if d.typed.1.elapsed() > Duration::from_secs(1) {
            d.typed.0.clear();
        }
        d.typed.0.extend(c.to_lowercase());
        d.typed.1 = Instant::now();
        let n = d.shown.len();
        // The same letter again goes on to the next one.
        let from = d.focus.map_or(0, |f| f + usize::from(d.typed.0.chars().count() == 1));
        if let Some(i) = (0..n).map(|i| (from + i) % n).find(|i| d.shown[*i].item.name.to_lowercase().starts_with(&d.typed.0)) {
            d.select(|j| j == i);
            d.go(Some(i));
        }
    });
}

fn down(window: isize, x: i32, y: i32, double: bool) {
    named(true);
    let ctrl = held(VK_CONTROL);
    unsafe {
        let _ = SetFocus(Some(hwnd(window)));
        SetCapture(hwnd(window));
    }
    let open = with(|d| {
        let n = d.screen_of(window)?;
        match d.hit(n, x, y) {
            Some(i) => {
                let was = d.shown[i].selected;
                if ctrl {
                    d.shown[i].selected = !was;
                    d.stale(i);
                } else if !was {
                    d.select(|j| j == i);
                }
                d.go(Some(i));
                d.press = (!double).then_some(Press { index: i, at: (x, y), was: was && !ctrl });
                double.then_some(())
            }
            None => {
                let kept = if ctrl { (0..d.shown.len()).filter(|i| d.shown[*i].selected).collect() } else { vec![] };
                if !ctrl {
                    d.select(|_| false);
                }
                d.band = Some(Band { screen: n, from: (x, y), to: (x, y), kept });
                None
            }
        }
    })
    .flatten();
    if open.is_some() {
        let _ = unsafe { ReleaseCapture() };
        act(window, None, true);
    }
}
fn motion(window: isize, x: i32, y: i32) {
    let dragged = with(|d| {
        let n = d.screen_of(window)?;
        if let Some(p) = &d.press {
            let far = unsafe { GetSystemMetrics(SM_CXDRAG) }.max(4);
            if (x - p.at.0).abs() < far && (y - p.at.1).abs() < far {
                return None;
            }
            let i = d.press.take()?.index;
            if !d.shown.get(i)?.selected {
                d.shown[i].selected = true;
            }
            d.held = Some(d.shown[i].cell);
            return Some(());
        }
        if let Some(mut b) = d.band.take() {
            let old = band(&b);
            b.to = (x, y);
            let q = band(&b);
            let inside = |i: usize| d.place(i).is_some_and(|(s, r)| s == b.screen && r.left < q.right && r.right > q.left && r.top < q.bottom && r.bottom > q.top);
            let on: Vec<bool> = (0..d.shown.len()).map(|i| inside(i) != b.kept.contains(&i)).collect();
            d.select(|i| on[i]);
            for r in [old, q] {
                let _ = unsafe { InvalidateRect(Some(hwnd(window)), Some(&r), false) };
            }
            d.band = Some(b);
            return None;
        }
        let i = d.hit(n, x, y);
        d.swap(|d| &mut d.hover, i);
        None
    })
    .flatten();
    if dragged.is_some() {
        let _ = unsafe { ReleaseCapture() };
        drag(window);
    } else {
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd(window), dwHoverTime: 0 };
        let _ = unsafe { TrackMouseEvent(&mut t) };
    }
}
fn up(window: isize) {
    let _ = unsafe { ReleaseCapture() };
    with(|d| {
        if let Some(p) = d.press.take() {
            if p.was {
                d.select(|i| i == p.index);
            }
        }
        if let Some(b) = d.band.take() {
            let _ = unsafe { InvalidateRect(Some(hwnd(window)), Some(&band(&b)), false) };
        }
    });
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    one::caught(m, || unsafe { answer(h, m, w, l) }).unwrap_or_default()
}
unsafe fn answer(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let me = id(h);
    let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
    if let Some(r) = items::forward(m, w, l) {
        return r;
    }
    unsafe {
        match m {
            WM_PAINT => {
                if DESK.with(|d| d.try_borrow().ok().and_then(|d| d.as_ref().map(|d| d.paint(me)))).is_none() {
                    return DefWindowProcW(h, m, w, l);
                }
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_WINDOWPOSCHANGING => {
                // Behind everything else, also when it gets the keyboard.
                let p = &mut *(l.0 as *mut WINDOWPOS);
                p.hwndInsertAfter = HWND_BOTTOM;
                p.flags &= !SWP_NOZORDER;
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => down(me, x, y, m == WM_LBUTTONDBLCLK),
            WM_MOUSEMOVE => motion(me, x, y),
            WM_LBUTTONUP => up(me),
            WM_CAPTURECHANGED => {
                with(|d| {
                    if d.band.take().is_some() {
                        d.all_stale();
                    }
                });
            }
            WM_MOUSELEAVE => {
                with(|d| d.swap(|d| &mut d.hover, None));
            }
            WM_RBUTTONDOWN => {
                named(true);
                with(|d| {
                    let n = d.screen_of(me)?;
                    let i = d.hit(n, x, y);
                    if !i.is_some_and(|i| d.shown[i].selected) {
                        d.select(|j| Some(j) == i);
                    }
                    if i.is_some() {
                        d.go(i);
                    }
                    Some(())
                });
            }
            WM_RBUTTONUP => {
                let on = with(|d| d.screen_of(me).and_then(|n| d.hit(n, x, y))).flatten().is_some();
                let mut p = POINT { x, y };
                let _ = ClientToScreen(h, &mut p);
                menu(me, p.x, p.y, on);
            }
            // From the keyboard; the mouse has been dealt with.
            WM_CONTEXTMENU if l.0 == -1 => {
                let at = with(|d| {
                    let i = d.focus.filter(|i| d.shown.get(*i).is_some_and(|s| s.selected));
                    i.and_then(|i| d.place(i)).map(|(n, r)| (d.screens[n].at.0 + (r.left + r.right) / 2, d.screens[n].at.1 + (r.top + r.bottom) / 2))
                })
                .flatten();
                let (x, y) = at.unwrap_or_else(|| with(|d| d.screens.first().map(|s| (s.at.0 + 40, s.at.1 + 40))).flatten().unwrap_or_default());
                menu(me, x, y, at.is_some());
            }
            WM_KEYDOWN => key(me, VIRTUAL_KEY(w.0 as u16)),
            WM_CHAR => char::decode_utf16([w.0 as u16]).flatten().for_each(typed),
            WM_COMMAND if (w.0 >> 16) as u32 == EN_KILLFOCUS => named(true),
            WM_SETFOCUS | WM_KILLFOCUS => {
                with(|d| d.all_stale());
            }
            NEWS => news(),
            CHANGED => {
                SetTimer(Some(h), RELOAD, 200, None);
            }
            // Several come together, and screens take a moment.
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                SetTimer(Some(h), REBUILD, 500, None);
            }
            WM_SETTINGCHANGE => {
                SetTimer(Some(h), REBUILD, 300, None);
            }
            WM_TIMER => {
                let _ = KillTimer(Some(h), w.0);
                match w.0 {
                    RELOAD => reload(),
                    _ => rebuild(false),
                }
            }
            WM_CLOSE => PostQuitMessage(0),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

/// Whether there is a desktop of ours, in whatever process.
pub fn there() -> bool {
    unsafe { FindWindowW(CLASS, None) }.is_ok()
}
/// Whether it is one of this process.
pub fn here() -> bool {
    HOST.load(std::sync::atomic::Ordering::Relaxed) != 0
}
/// Ends the one in this process.
pub fn close() {
    let h = HOST.load(std::sync::atomic::Ordering::Relaxed);
    if h != 0 {
        let _ = unsafe { PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

struct Ear(HWND);
impl Drop for Ear {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
        HOST.store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Shows the desktop on this thread until it is closed. `main` gets the window of the first screen, also when there is a new one.
pub fn run(main: impl Fn(isize) + 'static) -> Result<()> {
    unsafe {
        OleInitialize(None)?;
        MAIN.set(Some(Box::new(main)));
        let done = stay();
        OleUninitialize();
        done
    }
}
unsafe fn stay() -> Result<()> {
    unsafe {
        let module = GetModuleHandleW(None)?.into();
        let c = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: module, hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: CLASS, ..Default::default() };
        if RegisterClassW(&c) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(Error::from_thread());
        }
        let folder = Rc::new(Folder::open(instead().as_deref())?);
        // Hears from the workers for as long as this runs, whatever becomes of the screens.
        let ear = CreateWindowExW(Default::default(), CLASS, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None)?;
        let _ear = Ear(ear);
        HOST.store(id(ear), std::sync::atomic::Ordering::Relaxed);
        let (work, jobs) = channel();
        let (out, news) = channel();
        let window = id(ear);
        util::thread("desktop work", move || {
            // The shell wants an apartment for pictures, which `thread` does not give.
            let ole = OleInitialize(None).is_ok();
            serve(jobs, out, window);
            if ole {
                OleUninitialize();
            }
        });
        let stop = CreateEventW(None, true, false, None)?;
        let watched = stop.0 as isize;
        util::thread("desktop watch", move || watch(folders(), window, watched));

        let all = screens()?;
        let _ = work.send(Work::Paper(all.iter().map(|s| s.at).collect()));
        let kept = smooth_core::store::load(&home().join("places.json"));
        let desk = Desk {
            folder: folder.clone(),
            screens: all,
            shown: vec![],
            kept,
            paper: Paper { files: vec![], fit: crate::picture::Fit::Fill, colour: GetSysColor(COLOR_DESKTOP) },
            focus: None,
            hover: None,
            lit: None,
            press: None,
            band: None,
            edit: None,
            coming: None,
            held: None,
            work,
            news,
            typed: (String::new(), Instant::now()),
            arrow: Arrow::new(),
        };
        DESK.set(Some(desk));
        reload();
        show();

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            let edit = with(|d| d.edit.as_ref().map(|e| e.0)).flatten();
            if m.message == WM_KEYDOWN && edit == Some(id(m.hwnd)) && matches!(VIRTUAL_KEY(m.wParam.0 as u16), VK_RETURN | VK_ESCAPE) {
                named(m.wParam.0 as u16 == VK_RETURN.0);
                continue;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let _ = SetEvent(stop);
        std::mem::drop(DESK.take());
        Ok(())
    }
}
