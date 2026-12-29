//! The patches. Windows' own calls come back here in the middle of others, so they only note what happened; `work` does the rest,
//! one thing after the other.
//!
//! A patch is owned by the window it covers, which keeps it right above that one at every moment. Windows then also ties the keyboard
//! and the pointer of both together, and through us those of all programs: when one hung, a click on another took seconds to get
//! there. So that tie is undone at once, see `create`.
use crate::{name_of, paint, skips, Kind, Look, HOST, OURS, SKIP_FILE};
use smooth_platform::{one, util};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Security::TOKEN_QUERY;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const PATCH: PCWSTR = w!("WindowsShellButtons");
const TIMER: usize = 1;
/// When to look at the title bar after something changed: soon, when Windows has finished fading, and for programs that take
/// their time to draw it.
const LOOKS: [u32; 3] = [60, 260, 1200];

#[derive(Clone, Copy, Debug)]
enum Ev {
    /// A window came, or came back.
    Here(isize),
    Moved(isize),
    /// Hidden or minimised.
    Away(isize),
    /// Closed.
    Gone(isize),
    /// Another window has the keyboard.
    Front(isize),
    /// These are about a patch.
    Pointer(isize, i32),
    Leave(isize),
    Down(isize, i32),
    Up(isize, i32),
    Tick(isize),
    Dead(isize),
    /// Where the buttons of its window really are, as it is now: maximised or not, and on which scale.
    Measured(isize, (bool, u32), Area),
    /// Some window went above or below others.
    Order,
    /// Colours, contrast or screens changed.
    Settings,
    /// The program of this patch keeps its own buttons from now on.
    Skip(isize),
}

thread_local! {
    static EVENTS: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static STATE: RefCell<State> = RefCell::new(State::default());
    static KNOWN: RefCell<Known> = RefCell::new(Known::default());
}

/// From the right edge of what can be seen of a window to where its buttons begin, and from the top edge to where they end.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Area {
    left: i32,
    bottom: i32,
}
/// What the measuring thread sends to a patch. `wParam` is the state of the window, `lParam` the area.
const MEASURED: u32 = WM_APP + 1;

fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
fn id(h: HWND) -> isize {
    h.0 as isize
}

/// Which title bar: of what program, on which scale, maximised, in front, and how high.
type Bar = (Rc<str>, u32, bool, bool, usize);
/// What was seen before, so that a patch need not wait for the next look when its window changes, or for one that is new.
#[derive(Default)]
struct Known {
    columns: HashMap<Bar, Vec<u32>>,
    areas: HashMap<(Rc<str>, (bool, u32)), Area>,
}

struct Patch {
    /// The name of its program.
    program: Rc<str>,
    window: isize,
    target: isize,
    thread: u32,
    /// Of the window, when the place was last worked out.
    size: (i32, i32),
    /// What it was then: its state and its style.
    kind: Option<((bool, u32), WINDOW_STYLE)>,
    /// Where the buttons are, from the right and the top edge of the window.
    inset: (i32, i32),
    w: i32,
    scale: f32,
    /// What its window itself says about its buttons, for each state it has been in. Browsers draw larger ones than Windows knows of.
    areas: HashMap<(bool, u32), Area>,
    /// The title bar beside the buttons. Empty until it could be seen.
    column: Vec<u32>,
    /// Which one that is.
    now: Option<Bar>,
    look: Look,
    /// Until when it is pressed on the button it began on.
    pressed: Option<Kind>,
    shown: bool,
    /// There are buttons to lay it over: not in full screen, for one.
    wanted: bool,
    looks: usize,
    /// How often it was put in its place, since when.
    raised: (Instant, u32),
    /// While its window is moved by the patch: from the pointer to its corner.
    taken: Option<(i32, i32)>,
    painted: Option<(Vec<u32>, Look, i32)>,
}

#[derive(Default)]
struct State {
    /// By window they belong to.
    patches: HashMap<isize, Patch>,
    /// What tells us that the windows of a thread move, and how many of them we follow.
    threads: HashMap<u32, (isize, usize)>,
    front: isize,
    skip: BTreeSet<String>,
    contrast: bool,
    /// To the thread that asks windows about their buttons.
    ask: Option<Sender<(isize, isize)>>,
}

fn list() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?).join("WindowsShell").join(SKIP_FILE))
}

fn push(e: Ev) {
    EVENTS.with_borrow_mut(|q| {
        // A window that is dragged moves many times before we look; only where it is now matters.
        // And every patch hears of new settings.
        if matches!((q.back(), &e), (Some(Ev::Moved(a)), Ev::Moved(b)) if a == b) || matches!((q.back(), &e), (Some(Ev::Settings), Ev::Settings) | (Some(Ev::Order), Ev::Order)) {
            return;
        }
        q.push_back(e);
    });
}
fn work() {
    if BUSY.replace(true) {
        return;
    }
    while let Some(e) = EVENTS.with_borrow_mut(|q| q.pop_front()) {
        STATE.with_borrow_mut(|s| s.event(e));
    }
    BUSY.set(false);
}

unsafe extern "system" fn heard(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    one::caught(0, || unsafe { note(event, h, object, child) });
}
unsafe fn note(event: u32, h: HWND, object: i32, child: i32) {
    if event == EVENT_OBJECT_REORDER {
        // Of the windows themselves, not of what is in one.
        if h == GetDesktopWindow() {
            push(Ev::Order);
            work();
        }
        return;
    }
    if h.is_invalid() || object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    let h = id(h);
    push(match event {
        EVENT_OBJECT_LOCATIONCHANGE => Ev::Moved(h),
        EVENT_OBJECT_HIDE | EVENT_OBJECT_CLOAKED | EVENT_SYSTEM_MINIMIZESTART => Ev::Away(h),
        EVENT_OBJECT_DESTROY => Ev::Gone(h),
        EVENT_SYSTEM_FOREGROUND => Ev::Front(h),
        _ => Ev::Here(h),
    });
    work();
}

fn x_of(l: LPARAM) -> i32 {
    l.0 as i16 as i32
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    one::caught(m, || unsafe { patch(h, m, w, l) }).unwrap_or_default()
}
unsafe fn patch(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let me = id(h);
    match m {
        WM_MOUSEMOVE => push(Ev::Pointer(me, x_of(l))),
        WM_MOUSELEAVE => push(Ev::Leave(me)),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => push(Ev::Down(me, x_of(l))),
        WM_LBUTTONUP => push(Ev::Up(me, x_of(l))),
        WM_RBUTTONUP => {
            if menu(h) {
                push(Ev::Skip(me));
            }
        }
        WM_TIMER => push(Ev::Tick(me)),
        MEASURED => push(Ev::Measured(me, (w.0 & 1 != 0, (w.0 >> 1) as u32), Area { left: l.0 as i32, bottom: (l.0 >> 32) as i32 })),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_THEMECHANGED => push(Ev::Settings),
        WM_NCDESTROY => push(Ev::Dead(me)),
        _ => return DefWindowProcW(h, m, w, l),
    }
    work();
    LRESULT(0)
}

unsafe extern "system" fn host(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    one::caught(m, || unsafe { hub(h, m, w, l) }).unwrap_or_default()
}
unsafe fn hub(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_CLOSE | WM_ENDSESSION => PostQuitMessage(0),
        // Sent to the windows at the top, which a program that has nothing to lay over does not have otherwise.
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_THEMECHANGED => {
            push(Ev::Settings);
            work();
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

/// The menu of the right mouse button. Whether the program is to keep its own.
fn menu(h: HWND) -> bool {
    unsafe {
        let vi = windows::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff == 0x2a;
        let Ok(m) = CreatePopupMenu() else { return false };
        let text = if vi { w!("Giữ nút gốc cho chương trình này") } else { w!("Keep the original buttons of this program") };
        let _ = AppendMenuW(m, MF_STRING, 1, text);
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(h);
        let chosen = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTALIGN, p.x, p.y, None, h, None);
        let _ = DestroyMenu(m);
        // The menu needed the keyboard; it goes back to the window we belong to.
        if GetForegroundWindow() == h {
            let _ = SetForegroundWindow(hwnd(GetWindowLongPtrW(h, GWLP_USERDATA)));
        }
        chosen.0 == 1
    }
}

fn contrast() -> bool {
    let mut c = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, c.cbSize, Some(&mut c as *mut _ as _), Default::default()).is_ok() && c.dwFlags.contains(HCF_HIGHCONTRASTON) }
}

/// Programs that run as administrator do not listen to us, and the buttons would do nothing.
fn listens(pid: u32) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut t = HANDLE::default();
        let ok = OpenProcessToken(p, TOKEN_QUERY, &mut t).is_ok();
        for h in [p, t] {
            if !h.is_invalid() {
                let _ = CloseHandle(h);
            }
        }
        ok
    }
}

/// Our own windows have round buttons already, though not of the kind Windows knows of.
fn ours(h: HWND) -> bool {
    let mut b = [0u16; 32];
    let n = unsafe { GetClassNameW(h, &mut b) } as usize;
    OURS.contains(&String::from_utf16_lossy(&b[..n]).as_str())
}

/// A window with a title bar that has buttons, on show now.
fn has_buttons(h: HWND) -> bool {
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongW(h, GWL_STYLE) as u32);
        let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        style.contains(WS_CAPTION | WS_SYSMENU | WS_VISIBLE) && !style.contains(WS_CHILD) && !ex.contains(WS_EX_TOOLWINDOW) && !ex.contains(WS_EX_LAYOUTRTL) && cloaked == 0 && !IsIconic(h).as_bool()
    }
}

/// The state of a window that decides where its buttons are.
fn state(h: HWND) -> (bool, u32) {
    unsafe { (IsZoomed(h).as_bool(), GetDpiForWindow(h).max(96)) }
}
/// What can be seen of a window.
fn frame(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).ok()? };
    if unsafe { IsZoomed(h) }.as_bool() {
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m) }.as_bool() {
            r = RECT { left: r.left.max(m.rcMonitor.left), top: r.top.max(m.rcMonitor.top), right: r.right.min(m.rcMonitor.right), bottom: r.bottom.min(m.rcMonitor.bottom) };
        }
    }
    Some(r)
}

/// Asks a window what is where, as Windows does when the pointer is there. It may take its time, so this has a thread of its own.
fn measure(h: HWND) -> Option<Area> {
    let r = frame(h)?;
    let s = unsafe { GetDpiForWindow(h) }.max(96) as i32;
    let dip = |v: i32| v * s / 96;
    // None if it does not answer.
    let hit = |x: i32, y: i32| {
        let (mut out, at) = (0usize, (y as u32) << 16 | (x as u32 & 0xffff));
        let ok = unsafe { SendMessageTimeoutW(h, WM_NCHITTEST, WPARAM(0), LPARAM(at as i32 as isize), SMTO_ABORTIFHUNG | SMTO_BLOCK, 100, Some(&mut out)) };
        (ok.0 != 0).then_some(out as u32)
    };
    let (x, y) = (r.right - dip(20), r.top + dip(14));
    if hit(x, y)? != HTCLOSE {
        return None;
    }
    let button = |k: u32| [HTCLOSE, HTMAXBUTTON, HTMINBUTTON, HTHELP].contains(&k);
    let mut left = x;
    // There may be a thin line between two of them.
    while left > r.left && x - left < dip(260) && (button(hit(left - 1, y)?) || button(hit(left - 1 - dip(3), y)?)) {
        left -= 1;
    }
    let mut bottom = y + 1;
    while bottom < r.bottom && bottom - r.top < dip(80) && hit(x, bottom)? == HTCLOSE {
        bottom += 1;
    }
    Some(Area { left: r.right - left, bottom: bottom - r.top })
}
fn measuring(asked: Receiver<(isize, isize)>) {
    while let Ok((patch, target)) = asked.recv() {
        let before = state(hwnd(target));
        let Some(a) = measure(hwnd(target)) else { continue };
        if state(hwnd(target)) == before {
            let _ = unsafe { PostMessageW(Some(hwnd(patch)), MEASURED, WPARAM((before.1 as usize) << 1 | usize::from(before.0)), LPARAM((a.bottom as isize) << 32 | a.left as isize)) };
        }
    }
}

/// Where the buttons are, from the left and the top edge of the window.
fn bounds(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { DwmGetWindowAttribute(h, DWMWA_CAPTION_BUTTON_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).ok()? };
    (r.right - r.left >= 24 && r.bottom - r.top >= 16 && r.bottom - r.top < 200).then_some(r)
}

impl State {
    fn event(&mut self, e: Ev) {
        match e {
            Ev::Here(h) => self.here(h),
            Ev::Moved(h) => self.place(h),
            Ev::Away(h) => {
                if let Some(p) = self.patches.get_mut(&h) {
                    p.wanted = false;
                    p.hide();
                }
            }
            Ev::Front(h) => {
                self.here(h);
                let before = std::mem::replace(&mut self.front, h);
                for t in [before, h] {
                    if let Some(p) = self.patches.get_mut(&t) {
                        p.look.front = t == h;
                        p.recall(p.column.len());
                        p.look_soon();
                        p.show();
                        if p.shown {
                            p.raise();
                        }
                    }
                }
            }
            Ev::Gone(h) => self.forget(h),
            Ev::Order => {
                // Should one have gone without a word.
                let gone: Vec<isize> = self.patches.keys().copied().filter(|t| !unsafe { IsWindow(Some(hwnd(*t))) }.as_bool()).collect();
                for t in gone {
                    self.forget(t);
                }
                self.patches.values_mut().filter(|p| p.shown).for_each(Patch::raise);
            }
            Ev::Settings => {
                self.contrast = contrast();
                let all: Vec<isize> = self.patches.keys().copied().collect();
                for t in all {
                    self.patches.get_mut(&t).unwrap().size = (0, 0);
                    self.place(t);
                    if let Some(p) = self.patches.get_mut(&t) {
                        p.look_soon();
                    }
                }
            }
            Ev::Dead(patch) => {
                if let Some(t) = self.target_of(patch) {
                    self.forget(t);
                }
            }
            Ev::Measured(patch, state, area) => {
                let Some(t) = self.target_of(patch) else { return };
                let p = self.patches.get_mut(&t).unwrap();
                KNOWN.with_borrow_mut(|k| k.areas.insert((p.program.clone(), state), area));
                if p.areas.insert(state, area) != Some(area) {
                    p.size = (0, 0);
                    self.place(t);
                    self.with(patch, |p| {
                        p.see();
                        p.show();
                    });
                }
            }
            Ev::Skip(patch) => self.keep_own(patch),
            Ev::Tick(patch) => {
                let Some(t) = self.target_of(patch) else { return };
                self.patches.get_mut(&t).unwrap().size = (0, 0);
                self.place(t);
                if let Some(p) = self.patches.get_mut(&t) {
                    if let Some(ask) = &self.ask {
                        let _ = ask.send((p.window, p.target));
                    }
                    p.tick();
                }
            }
            Ev::Pointer(patch, x) => self.with(patch, |p| p.pointer(x)),
            Ev::Leave(patch) => self.with(patch, |p| {
                p.look.over = false;
                p.show();
            }),
            Ev::Down(patch, x) => self.with(patch, |p| p.down(x)),
            Ev::Up(patch, x) => self.with(patch, |p| p.up(x)),
        }
    }

    fn target_of(&self, patch: isize) -> Option<isize> {
        self.patches.values().find(|p| p.window == patch).map(|p| p.target)
    }
    fn with(&mut self, patch: isize, f: impl FnOnce(&mut Patch)) {
        if let Some(p) = self.patches.values_mut().find(|p| p.window == patch) {
            f(p);
        }
    }

    fn here(&mut self, h: isize) {
        if self.patches.contains_key(&h) {
            self.patches.get_mut(&h).unwrap().size = (0, 0);
            self.place(h);
            if let Some(p) = self.patches.get_mut(&h) {
                p.look_soon();
            }
            return;
        }
        let target = hwnd(h);
        if self.contrast || !has_buttons(target) || ours(target) || bounds(target).is_none() {
            return;
        }
        let mut pid = 0;
        let thread = unsafe { GetWindowThreadProcessId(target, Some(&mut pid)) };
        if pid == 0 || pid == std::process::id() || !listens(pid) {
            return;
        }
        let Some(name) = util::process_path(pid).map(|p| name_of(&p)) else { return };
        if self.skip.contains(&name) {
            return;
        }
        let Ok(window) = create(target) else { return };
        let program: Rc<str> = name.into();
        let areas = KNOWN.with_borrow(|k| k.areas.iter().filter(|a| a.0 .0 == program).map(|a| (a.0 .1, *a.1)).collect());
        let p = Patch {
            program,
            window: id(window),
            target: h,
            thread,
            size: (0, 0),
            kind: None,
            inset: (0, 0),
            w: 0,
            scale: 1.0,
            areas,
            column: vec![],
            now: None,
            look: Look { front: h == self.front, ..Look::default() },
            pressed: None,
            shown: false,
            wanted: false,
            looks: 0,
            raised: (Instant::now(), 0),
            taken: None,
            painted: None,
        };
        // At once, so that it is known when the patch is shown for the first time.
        if let Some(ask) = &self.ask {
            let _ = ask.send((p.window, h));
        }
        self.patches.insert(h, p);
        self.threads.entry(thread).or_insert_with(|| (follow(pid, thread), 0)).1 += 1;
        self.place(h);
        if let Some(p) = self.patches.get_mut(&h) {
            p.look_soon();
        }
    }

    /// Puts the patch where the buttons are, or hides it while there are none.
    fn place(&mut self, h: isize) {
        let contrast = self.contrast;
        let Some(p) = self.patches.get_mut(&h) else { return };
        p.wanted = !contrast && has_buttons(hwnd(h)) && p.follow();
        p.show();
    }

    fn forget(&mut self, h: isize) {
        let Some(p) = self.patches.remove(&h) else { return };
        if let Some(t) = self.threads.get_mut(&p.thread) {
            t.1 -= 1;
            if t.1 == 0 {
                let _ = unsafe { UnhookWinEvent(HWINEVENTHOOK(t.0 as _)) };
                self.threads.remove(&p.thread);
            }
        }
        let _ = unsafe { DestroyWindow(hwnd(p.window)) };
    }

    fn keep_own(&mut self, patch: isize) {
        let name = |t: isize| {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(hwnd(t), Some(&mut pid)) };
            util::process_path(pid).map(|p| name_of(&p))
        };
        let Some(program) = self.target_of(patch).and_then(name) else { return };
        let all: Vec<isize> = self.patches.keys().copied().filter(|t| name(*t).as_ref() == Some(&program)).collect();
        for t in all {
            self.forget(t);
        }
        self.skip.insert(program);
        if let Some(file) = list() {
            let text: String = self.skip.iter().map(|n| format!("{n}\r\n")).collect();
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(file, text);
        }
    }
}

fn create(target: HWND) -> Result<HWND> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let new = |owner| CreateWindowExW(ex, PATCH, w!(""), WS_POPUP, 0, 0, 1, 1, owner, None, Some(module.into()), None);
        let mut h = new(Some(target))?;
        if !AttachThreadInput(GetCurrentThreadId(), GetWindowThreadProcessId(target, None), false).as_bool() {
            // Then rather on its own, and in its place a moment later: see `raise`.
            let _ = DestroyWindow(h);
            h = new(None)?;
        }
        SetWindowLongPtrW(h, GWLP_USERDATA, id(target));
        // Not in the pictures of Win+Tab, and "show desktop" does not see it.
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED, &on as *const _ as _, 4);
        Ok(h)
    }
}

/// Only the threads that have windows we follow: for all of them we would hear of every move of the pointer.
fn follow(pid: u32, thread: u32) -> isize {
    let e = EVENT_OBJECT_LOCATIONCHANGE;
    unsafe { SetWinEventHook(e, e, None, Some(heard), pid, thread, WINEVENT_OUTOFCONTEXT).0 as isize }
}

impl Patch {
    /// As `bounds`, but only what can be seen, and as large as the window says they are.
    fn bounds(&self) -> Option<RECT> {
        let t = hwnd(self.target);
        let mut b = bounds(t)?;
        let mut r = RECT::default();
        unsafe { GetWindowRect(t, &mut r).ok()? };
        let Some(f) = frame(t) else { return Some(b) };
        // A maximised window reaches a little beyond the screen.
        (b.top, b.right) = (b.top.max(f.top - r.top), b.right.min(f.right - r.left));
        let now = state(t);
        // Not asked yet since it was maximised or made smaller: then most likely as before.
        if let Some(a) = self.areas.get(&now).or_else(|| self.areas.get(&(!now.0, now.1))) {
            let (left, bottom) = (f.right - r.left - a.left, f.top - r.top + a.bottom);
            // The usual ones answer with sizes of long ago, smaller than what Windows paints.
            if bottom > b.bottom + 2 || left < b.left - 2 {
                b = RECT { left, top: f.top - r.top, right: f.right - r.left, bottom };
            }
        }
        (b.right > b.left && b.bottom > b.top).then_some(b)
    }

    fn bar(&self, h: usize) -> Bar {
        (self.program.clone(), (self.scale * 96.0) as u32, self.look.maximised, self.look.front, h)
    }
    /// The title bar as it is now is that high. Until it can be seen it is taken to look as it did the last time, or else as it did a
    /// moment ago. A window that is new waits for the first look: it is only fading in.
    fn recall(&mut self, h: usize) {
        let bar = self.bar(h);
        if self.now.replace(bar.clone()) == Some(bar.clone()) || self.column.is_empty() || h == 0 {
            return;
        }
        let known = KNOWN.with_borrow(|k| k.columns.get(&bar).cloned());
        if let Some(c) = known {
            self.column = c;
        } else if self.column.len() != h {
            let n = self.column.len();
            self.column = (0..h).map(|y| self.column[y * n / h]).collect();
        }
        self.look_soon();
    }

    /// Goes where the buttons are now. `false` if there are none.
    fn follow(&mut self) -> bool {
        let t = hwnd(self.target);
        let mut r = RECT::default();
        if unsafe { GetWindowRect(t, &mut r) }.is_err() {
            return false;
        }
        let size = (r.right - r.left, r.bottom - r.top);
        let style = WINDOW_STYLE(unsafe { GetWindowLongW(t, GWL_STYLE) } as u32);
        if size != self.size && self.size != (0, 0) && self.kind == Some((state(t), style)) {
            // Pulled larger or smaller the buttons keep their distance from the edge. To ask for them each time would be a step behind.
            self.size = size;
            self.look_soon();
        } else if size != self.size {
            let Some(b) = self.bounds() else { return false };
            self.kind = Some((state(t), style));
            self.size = size;
            self.scale = unsafe { GetDpiForWindow(t) }.max(96) as f32 / 96.0;
            self.look.maximised = unsafe { IsZoomed(t) }.as_bool();
            self.look.minimise = style.contains(WS_MINIMIZEBOX);
            self.look.zoom = style.contains(WS_MAXIMIZEBOX);
            // The line around the window stays free.
            let line = if self.look.maximised { 0 } else { 1 };
            let h = (b.bottom - b.top - line).max(1) as usize;
            (self.inset, self.w) = ((size.0 - b.left, b.top + line), b.right - b.left - line);
            self.recall(h);
        }
        let (x, y) = (r.right - self.inset.0, r.top + self.inset.1);
        let _ = unsafe { SetWindowPos(hwnd(self.window), None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOREDRAW) };
        true
    }

    fn hide(&mut self) {
        if std::mem::take(&mut self.shown) {
            let _ = unsafe { ShowWindow(hwnd(self.window), SW_HIDE) };
        }
        (self.look.over, self.look.down, self.pressed) = (false, None, None);
    }

    /// Shows the patch, once it is known what it has to look like.
    fn show(&mut self) {
        if !self.wanted || self.column.is_empty() || self.w <= 0 {
            return self.hide();
        }
        if self.painted.as_ref().is_none_or(|p| p.0 != self.column || p.1 != self.look || p.2 != self.w) {
            let corner = if self.look.maximised { 0.0 } else { 8.0 * self.scale - 1.0 };
            let pixels = paint(self.w as usize, &self.column, self.scale, corner, &self.look);
            if put(hwnd(self.window), &pixels, self.w, self.column.len() as i32) {
                self.painted = Some((self.column.clone(), self.look, self.w));
            }
        }
        if !std::mem::replace(&mut self.shown, true) {
            self.raise();
        }
    }

    /// Shows it right above its window, wherever that is, also among those that are always on top. Nothing if it is there.
    fn raise(&mut self) {
        let (me, t) = (hwnd(self.window), hwnd(self.target));
        let top = |h: HWND| WINDOW_EX_STYLE(unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32).contains(WS_EX_TOPMOST);
        unsafe {
            let before = GetWindow(t, GW_HWNDPREV).ok();
            if before == Some(me) && top(me) == top(t) && IsWindowVisible(me).as_bool() {
                return;
            }
            // Should another program want the very same place, one of us has to give in.
            let now = Instant::now();
            if now - self.raised.0 > Duration::from_secs(1) {
                self.raised = (now, 0);
            }
            self.raised.1 += 1;
            if self.raised.1 > 30 {
                return;
            }
            let how = SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            if top(me) != top(t) {
                let _ = SetWindowPos(me, Some(if top(t) { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, how);
            }
            // Behind one that is always on top it would become one too, so the first of the others goes to the top of these.
            let above = GetWindow(t, GW_HWNDPREV).ok().filter(|b| *b == me || top(*b) == top(t));
            let (above, stay) = match above {
                Some(b) if b == me => (HWND_TOP, SWP_NOZORDER),
                Some(b) => (b, SET_WINDOW_POS_FLAGS(0)),
                None if top(t) => (HWND_TOPMOST, SET_WINDOW_POS_FLAGS(0)),
                None => (HWND_TOP, SET_WINDOW_POS_FLAGS(0)),
            };
            let _ = SetWindowPos(me, Some(above), 0, 0, 0, 0, how | stay);
        }
    }

    fn look_soon(&mut self) {
        self.looks = 0;
        unsafe { SetTimer(Some(hwnd(self.window)), TIMER, LOOKS[0], None) };
    }
    fn tick(&mut self) {
        self.see();
        self.show();
        self.looks += 1;
        unsafe {
            match LOOKS.get(self.looks) {
                Some(ms) => drop(SetTimer(Some(hwnd(self.window)), TIMER, *ms, None)),
                None => drop(KillTimer(Some(hwnd(self.window)), TIMER)),
            }
        }
    }

    /// Reads the title bar right beside the buttons off the screen, unless something else is in front of it there.
    fn see(&mut self) {
        let mut r = RECT::default();
        let h = self.look_height();
        if h == 0 || unsafe { GetWindowRect(hwnd(self.target), &mut r) }.is_err() {
            return;
        }
        let (x, y) = (r.right - self.inset.0 - 3, r.top + self.inset.1);
        let ours = |y: i32| unsafe { id(GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT)) == self.target };
        // Above the screen there is nothing to be read, when maximised.
        if ![y.max(r.top + 9), y + h as i32 / 2, y + h as i32 - 1].into_iter().all(ours) {
            if self.column.is_empty() {
                self.column = KNOWN.with_borrow(|k| k.columns.get(&self.bar(h)).cloned()).unwrap_or_default();
            }
            return;
        }
        if let Some(c) = read(x, y, h as i32) {
            self.column = c;
            // What is seen first may still be on its way.
            if self.looks > 0 {
                let bar = self.bar(h);
                KNOWN.with_borrow_mut(|k| {
                    if k.columns.len() > 500 {
                        k.columns.clear();
                    }
                    k.columns.insert(bar, self.column.clone());
                });
            }
        }
    }
    fn look_height(&self) -> usize {
        self.bounds().map_or(0, |b| (b.bottom - b.top - i32::from(!self.look.maximised)).max(0) as usize)
    }

    fn pointer(&mut self, x: i32) {
        if let Some(by) = self.taken {
            return self.carry(by);
        }
        if !std::mem::replace(&mut self.look.over, true) {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd(self.window), dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut t) };
        }
        self.look.down = self.pressed.filter(|k| self.look.at(x, self.w, self.scale) == Some(*k));
        self.show();
    }

    fn down(&mut self, x: i32) {
        self.pressed = self.look.at(x, self.w, self.scale);
        self.look.down = self.pressed;
        if self.pressed.is_some() {
            unsafe { SetCapture(hwnd(self.window)) };
        } else {
            self.take();
        }
        self.show();
    }

    /// Beside the buttons it is the title bar: the window can be taken there. It does not know of a button pressed over us, so we
    /// move it ourselves.
    fn take(&mut self) {
        let t = hwnd(self.target);
        let (mut r, mut p) = (RECT::default(), POINT::default());
        unsafe {
            let _ = SetForegroundWindow(t);
            if !IsZoomed(t).as_bool() && GetWindowRect(t, &mut r).is_ok() && GetCursorPos(&mut p).is_ok() {
                self.taken = Some((r.left - p.x, r.top - p.y));
                SetCapture(hwnd(self.window));
            }
        }
    }
    fn carry(&mut self, by: (i32, i32)) {
        let mut p = POINT::default();
        unsafe {
            if GetKeyState(VK_LBUTTON.0 as i32) >= 0 {
                self.taken = None;
            } else if GetCursorPos(&mut p).is_ok() {
                // It does this when it gets to it: we do not wait for it.
                let how = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
                let _ = SetWindowPos(hwnd(self.target), None, p.x + by.0, p.y + by.1, 0, 0, how);
            }
        }
    }

    fn up(&mut self, x: i32) {
        if self.taken.take().is_some() {
            let _ = unsafe { ReleaseCapture() };
        }
        let Some(k) = self.pressed.take() else { return };
        self.look.down = None;
        unsafe {
            let _ = ReleaseCapture();
            let t = hwnd(self.target);
            if self.look.at(x, self.w, self.scale) == Some(k) {
                if IsWindowEnabled(t).as_bool() {
                    let what = match k {
                        Kind::Minimise => SC_MINIMIZE,
                        Kind::Zoom if IsZoomed(t).as_bool() => SC_RESTORE,
                        Kind::Zoom => SC_MAXIMIZE,
                        Kind::Close => SC_CLOSE,
                    };
                    let _ = PostMessageW(Some(t), WM_SYSCOMMAND, WPARAM(what as usize), LPARAM(0));
                } else {
                    // It waits for a question of its own to be answered.
                    let _ = SetForegroundWindow(GetLastActivePopup(t));
                }
            }
        }
        self.show();
    }
}

fn canvas(w: i32, h: i32, f: impl FnOnce(HDC, HDC, *mut u32) -> bool) -> bool {
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let ok = match CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) => {
                let before = SelectObject(mem, b.into());
                let ok = !bits.is_null() && f(screen, mem, bits as *mut u32);
                SelectObject(mem, before);
                let _ = DeleteObject(b.into());
                ok
            }
            Err(_) => false,
        };
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        ok
    }
}
/// A line of the screen, one pixel wide.
fn read(x: i32, y: i32, h: i32) -> Option<Vec<u32>> {
    let mut out = vec![];
    let ok = canvas(1, h, |screen, mem, bits| unsafe {
        let ok = BitBlt(mem, 0, 0, 1, h, Some(screen), x, y, SRCCOPY).is_ok();
        let _ = GdiFlush();
        out = std::slice::from_raw_parts(bits, h as usize).iter().map(|c| c & 0xffffff).collect();
        ok
    });
    ok.then_some(out)
}
fn put(window: HWND, pixels: &[u32], w: i32, h: i32) -> bool {
    canvas(w, h, |screen, mem, bits| unsafe {
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits, pixels.len());
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(window, Some(screen), None, Some(&SIZE { cx: w, cy: h }), Some(mem), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA).is_ok()
    })
}

unsafe extern "system" fn found(h: HWND, _: LPARAM) -> BOOL {
    push(Ev::Here(id(h)));
    true.into()
}

pub fn run() -> Result<()> {
    unsafe {
        // One is enough.
        let one = Mutex(CreateMutexW(None, true, w!("WindowsShellButtons"))?);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        let name = HSTRING::from(HOST);
        for (class, f) in [(PCWSTR(name.as_ptr()), host as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (PATCH, proc)] {
            let c = WNDCLASSW { lpfnWndProc: Some(f), hInstance: module, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            // Switched off and on again in one process.
            if RegisterClassW(&c) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(Error::from_thread());
            }
        }
        let me = CreateWindowExW(WS_EX_TOOLWINDOW, &name, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None)?;
        STATE.with_borrow_mut(|s| {
            let (ask, asked) = channel();
            std::thread::spawn(move || measuring(asked));
            s.ask = Some(ask);
            s.contrast = contrast();
            s.front = id(GetForegroundWindow());
            s.skip = list().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| skips(&t)).unwrap_or_default();
        });
        let hooks = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_REORDER),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ]
        .map(|(a, b)| SetWinEventHook(a, b, None, Some(heard), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS));
        let _ = EnumWindows(Some(found), LPARAM(0));
        work();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
        // The process may go on without them.
        for h in hooks {
            let _ = UnhookWinEvent(h);
        }
        let state = STATE.take();
        for t in state.threads.values() {
            let _ = UnhookWinEvent(HWINEVENTHOOK(t.0 as _));
        }
        for p in state.patches.values() {
            let _ = DestroyWindow(hwnd(p.window));
        }
        drop(state);
        drop(one);
        // Last, since `quit` waits for this one.
        let _ = DestroyWindow(me);
    }
    Ok(())
}

struct Mutex(HANDLE);
impl Drop for Mutex {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Whether they are there in this process.
pub fn here() -> bool {
    unsafe { FindWindowW(&HSTRING::from(HOST), None) }.is_ok_and(|h| smooth_platform::wins::pid(h) == std::process::id())
}
/// Whether they are there, in whatever process.
pub fn there() -> bool {
    unsafe { FindWindowW(&HSTRING::from(HOST), None) }.is_ok()
}
/// Asks the running ones to end and waits a moment for them.
pub fn quit() {
    unsafe {
        let Ok(h) = FindWindowW(&HSTRING::from(HOST), None) else { return };
        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        let end = Instant::now() + Duration::from_secs(5);
        while IsWindow(Some(h)).as_bool() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
