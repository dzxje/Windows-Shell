//! The window and its messages. The window procedure only writes down what happened; the loop reads it afterwards, so nothing
//! is called back in the middle of something else.
use crate::look::{self, Spot};
use crate::os::util::{hwnd, id};
use smooth_platform::one::{self, Kind};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ime {
    /// Text being composed, with the caret in characters.
    Preedit(String, usize),
    Commit(String),
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// What happened. Points are physical pixels of the client area; they are negative left of and above it.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    /// The client area's size in pixels, and whether the window is maximised.
    Size(i32, i32, bool),
    Dpi,
    Move(i32, i32),
    Leave,
    Press(Button, i32, i32, Keys),
    Double(i32, i32, Keys),
    Release(Button, i32, i32, Keys),
    /// The fourth and fifth buttons of a mouse.
    History(bool),
    /// The mouse was taken away in the middle of a drag.
    Lost,
    Wheel(i32),
    /// The pointer is on the maximise button, which belongs to Windows' part of the window.
    MaxHover(bool),
    /// The button was pressed on it.
    MaxDown,
    Maximise,
    Key(u16, Keys),
    Char(char),
    Ime(Ime),
    Active(bool),
    Settings,
    Clipboard,
    Drives,
    Timer,
    Close,
    /// Files are being dragged over the window, and what is held meanwhile; none when they are gone.
    Over(Option<(i32, i32, Keys)>),
    /// Files were let go on a folder in the window.
    Dropped {
        paths: Vec<String>,
        into: String,
        moving: bool,
    },
    /// A screen reader wants something.
    Ask(crate::uia::Ask),
}

/// Posted by the workers: answers are waiting.
pub const WAKE: u32 = WM_APP + 1;

/// What the window procedure needs to know to answer where the title bar is. In physical pixels of the client area.
#[derive(Default)]
pub struct Hit {
    /// How far down the title bar reaches.
    pub title: i32,
    pub max: RECT,
    /// Places in the title bar that take clicks themselves.
    pub holes: Vec<RECT>,
    /// A menu is open: no part of the window moves it.
    pub blocked: bool,
    /// The smallest client area.
    pub min: (i32, i32),
}

type Pump = Rc<dyn Fn()>;

thread_local! {
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static HIT: RefCell<Hit> = RefCell::new(Hit::default());
    /// Runs the program while Windows has its own loop, as during a resize.
    static PUMP: RefCell<Option<Pump>> = const { RefCell::new(None) };
    static TEXT_CURSOR: Cell<bool> = const { Cell::new(false) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
    static CALLED: Cell<bool> = const { Cell::new(false) };
    static TRACKED: Cell<bool> = const { Cell::new(false) };
}

pub fn push(e: Ev) {
    QUEUE.with_borrow_mut(|q| {
        if matches!(e, Ev::Move(..)) && matches!(q.back(), Some(Ev::Move(..))) {
            q.pop_back();
        }
        q.push_back(e);
    });
    // Sent messages do not make `GetMessageW` return; a posted one does.
    if !CALLED.replace(true) {
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn next() -> Option<Ev> {
    let e = QUEUE.with_borrow_mut(|q| q.pop_front());
    if e.is_none() {
        CALLED.set(false);
    }
    e
}

pub fn set_hit(hit: Hit) {
    HIT.set(hit);
}
pub fn set_pump(pump: impl Fn() + 'static) {
    PUMP.set(Some(Rc::new(pump)));
}
pub fn pump() {
    // Cloned out first: what it does may bring us back here.
    let f = PUMP.with_borrow(|p| p.clone());
    if let Some(f) = f {
        f();
    }
}

pub fn text_cursor(on: bool) {
    if TEXT_CURSOR.replace(on) != on {
        apply_cursor();
    }
}
fn apply_cursor() {
    unsafe {
        if let Ok(c) = LoadCursorW(None, if TEXT_CURSOR.get() { IDC_IBEAM } else { IDC_ARROW }) {
            SetCursor(Some(c));
        }
    }
}

fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}
pub fn keys() -> Keys {
    Keys { ctrl: down(VK_CONTROL), shift: down(VK_SHIFT), alt: down(VK_MENU) }
}

/// The signed coordinates packed into an `LPARAM`.
fn point(l: LPARAM) -> (i32, i32) {
    ((l.0 & 0xffff) as i16 as i32, ((l.0 >> 16) & 0xffff) as i16 as i32)
}

fn dpi(h: HWND) -> u32 {
    unsafe { GetDpiForWindow(h) }.max(96)
}
/// The thickness of the resize border, which is also how far a maximised window reaches beyond the screen.
fn frame(h: HWND) -> i32 {
    let d = dpi(h);
    unsafe { GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d) }
}

fn hit_test(h: HWND, l: LPARAM) -> u32 {
    let (x, y) = point(l);
    let mut p = POINT { x, y };
    let mut r = RECT::default();
    unsafe {
        let _ = ScreenToClient(h, &mut p);
        let _ = GetClientRect(h, &mut r);
    }
    let f = frame(h);
    // The top border was taken into the client area with the caption.
    if !unsafe { IsZoomed(h) }.as_bool() && p.y < f {
        return if p.x < f {
            HTTOPLEFT
        } else if p.x >= r.right - f {
            HTTOPRIGHT
        } else {
            HTTOP
        };
    }
    let inside = |b: &RECT| p.x >= b.left && p.x < b.right && p.y >= b.top && p.y < b.bottom;
    HIT.with_borrow(|hit| {
        if hit.blocked {
            HTCLIENT
        } else if inside(&hit.max) {
            HTMAXBUTTON
        } else if p.y >= 0 && p.y < hit.title && !hit.holes.iter().any(inside) {
            HTCAPTION
        } else {
            HTCLIENT
        }
    })
}

/// Whether the pointer is still on this window. Going between the green button, which is part of the frame, and its
/// neighbours, which are not, Windows says that the pointer left; a move on the other side follows, so nothing is lost
/// by not believing it.
fn still_over(h: HWND) -> bool {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p).is_ok() && WindowFromPoint(p) == h }
}

unsafe fn ime_string(c: HIMC, kind: IME_COMPOSITION_STRING) -> Option<String> {
    unsafe {
        let bytes = ImmGetCompositionStringW(c, kind, None, 0);
        if bytes <= 0 {
            return (bytes == 0).then(String::new);
        }
        let mut buf = vec![0u16; bytes as usize / 2];
        let got = ImmGetCompositionStringW(c, kind, Some(buf.as_mut_ptr() as _), bytes as u32);
        if got < 0 {
            return None;
        }
        buf.truncate(got as usize / 2);
        Some(String::from_utf16_lossy(&buf))
    }
}

/// The number of characters before a position counted in UTF-16 units.
fn chars_before(s: &str, units: usize) -> usize {
    let mut n = 0;
    s.chars()
        .take_while(|c| {
            let before = n < units;
            n += c.len_utf16();
            before
        })
        .count()
}

unsafe fn composition(h: HWND, flags: u32) {
    unsafe {
        let c = ImmGetContext(h);
        if c.is_invalid() {
            return;
        }
        if flags & GCS_RESULTSTR.0 != 0 {
            if let Some(s) = ime_string(c, GCS_RESULTSTR) {
                push(Ev::Ime(Ime::Commit(s)));
            }
        }
        if flags & GCS_COMPSTR.0 != 0 {
            if let Some(s) = ime_string(c, GCS_COMPSTR) {
                let at = ImmGetCompositionStringW(c, GCS_CURSORPOS, None, 0).max(0) as usize;
                let at = chars_before(&s, at);
                push(Ev::Ime(Ime::Preedit(s, at)));
            }
        } else if flags == 0 {
            push(Ev::Ime(Ime::Preedit(String::new(), 0)));
        }
        let _ = ImmReleaseContext(h, c);
    }
}

/// Tells the input method where the caret is, in client pixels.
pub fn ime_at(window: isize, x: i32, y: i32, height: i32) {
    let h = hwnd(window);
    unsafe {
        let c = ImmGetContext(h);
        if !c.is_invalid() {
            let p = POINT { x, y };
            let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: p, rcArea: Default::default() });
            let _ = ImmSetCandidateWindow(c, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: p, rcArea: RECT { left: x, top: y, right: x + 1, bottom: y + height + 3 } });
            let _ = ImmReleaseContext(h, c);
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    one::caught(m, || unsafe { answer(h, m, w, l) }).unwrap_or_default()
}

unsafe fn answer(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // The context menu of Windows draws some of its items through us.
    if let Some(answer) = crate::os::menu::forward(m, w, l) {
        return answer;
    }
    unsafe {
        let (x, y) = point(l);
        let button = |b| push(Ev::Press(b, x, y, keys()));
        match m {
            WM_NCCALCSIZE if w.0 != 0 => {
                // Keep Windows' borders left, right and below, and take back the top, where the caption was.
                let p = l.0 as *mut NCCALCSIZE_PARAMS;
                let top = (*p).rgrc[0].top;
                let r = DefWindowProcW(h, m, w, l);
                if r.0 != 0 {
                    return r;
                }
                (*p).rgrc[0].top = top + if IsZoomed(h).as_bool() { frame(h) } else { 0 };
                return LRESULT(0);
            }
            WM_NCHITTEST => {
                let def = DefWindowProcW(h, m, w, l);
                if def.0 != HTCLIENT as isize {
                    return def;
                }
                return LRESULT(hit_test(h, l) as isize);
            }
            WM_NCMOUSEMOVE => {
                let on = w.0 == HTMAXBUTTON as usize;
                push(Ev::MaxHover(on));
                if !on {
                    push(Ev::Leave);
                }
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                if !on {
                    return DefWindowProcW(h, m, w, l);
                }
            }
            // WM_NCMOUSELEAVE
            0x02A2 => {
                if !still_over(h) {
                    push(Ev::MaxHover(false));
                }
            }
            // Left to Windows these would draw an old caption button over ours.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w.0 == HTMAXBUTTON as usize => push(Ev::MaxDown),
            WM_NCLBUTTONUP if w.0 == HTMAXBUTTON as usize => push(Ev::Maximise),
            WM_MOUSEMOVE => {
                if !TRACKED.replace(true) {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                    apply_cursor();
                }
                push(Ev::Move(x, y));
            }
            // WM_MOUSELEAVE
            0x02A3 => {
                TRACKED.set(false);
                if !still_over(h) {
                    push(Ev::Leave);
                }
            }
            WM_LBUTTONDOWN => {
                SetCapture(h);
                button(Button::Left);
            }
            WM_RBUTTONDOWN => button(Button::Right),
            WM_MBUTTONDOWN => button(Button::Middle),
            WM_LBUTTONDBLCLK => {
                SetCapture(h);
                push(Ev::Double(x, y, keys()));
            }
            WM_LBUTTONUP => {
                push(Ev::Release(Button::Left, x, y, keys()));
                let _ = ReleaseCapture();
            }
            WM_RBUTTONUP => push(Ev::Release(Button::Right, x, y, keys())),
            WM_MBUTTONUP => push(Ev::Release(Button::Middle, x, y, keys())),
            WM_XBUTTONUP => {
                push(Ev::History((w.0 >> 16) & 0xffff == 2));
                return LRESULT(1);
            }
            WM_CAPTURECHANGED => push(Ev::Lost),
            WM_MOUSEWHEEL => push(Ev::Wheel(i32::from((w.0 >> 16) as i16))),
            WM_SETCURSOR if (l.0 & 0xffff) as u32 == HTCLIENT => {
                apply_cursor();
                return LRESULT(1);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                // Keys an input method has taken arrive as VK_PROCESSKEY.
                let vk = w.0 as u16;
                if vk != VK_PROCESSKEY.0 {
                    push(Ev::Key(vk, keys()));
                }
                // Alt+F4 and Alt+Space are Windows'.
                if m == WM_SYSKEYDOWN && (vk == VK_F4.0 || vk == VK_SPACE.0) {
                    return DefWindowProcW(h, m, w, l);
                }
            }
            WM_SYSCHAR if w.0 != 32 => {}
            // Alt on its own would open a menu that is not there; Alt+Space (with its space) opens the window's.
            WM_SYSCOMMAND if (w.0 & 0xfff0) == SC_KEYMENU as usize && l.0 != 32 => {}
            WM_CHAR => {
                let u = w.0 as u16;
                if (0xD800..0xDC00).contains(&u) {
                    HIGH.set(u);
                } else {
                    let pair = [HIGH.take(), u];
                    let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
                    if let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() {
                        push(Ev::Char(c));
                    }
                }
            }
            WM_IME_SETCONTEXT => {
                // The composition is drawn in the field; only the list of candidates stays Windows'.
                return DefWindowProcW(h, m, w, LPARAM(l.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize)));
            }
            WM_IME_STARTCOMPOSITION => {}
            WM_IME_COMPOSITION => composition(h, l.0 as u32),
            WM_IME_ENDCOMPOSITION => push(Ev::Ime(Ime::End)),
            WM_SIZE => {
                if w.0 != SIZE_MINIMIZED as usize {
                    push(Ev::Size((l.0 & 0xffff) as i32, ((l.0 >> 16) & 0xffff) as i32, w.0 == SIZE_MAXIMIZED as usize));
                    pump();
                }
            }
            WM_GETMINMAXINFO => {
                let info = l.0 as *mut MINMAXINFO;
                let (mw, mh) = HIT.with_borrow(|hit| hit.min);
                let f = frame(h);
                (*info).ptMinTrackSize = POINT { x: mw + 2 * f, y: mh + f };
            }
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                push(Ev::Dpi);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                pump();
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_ACTIVATE => {
                push(Ev::Active(w.0 & 0xffff != WA_INACTIVE as usize));
                return DefWindowProcW(h, m, w, l);
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => push(Ev::Settings),
            // Battery saver going on or off.
            WM_POWERBROADCAST => {
                push(Ev::Settings);
                return LRESULT(1);
            }
            WM_CLIPBOARDUPDATE => push(Ev::Clipboard),
            WM_DEVICECHANGE => {
                if crate::os::places::drive_change(m, w, l).is_some() {
                    push(Ev::Drives);
                }
                return LRESULT(1);
            }
            WM_TIMER => {
                let _ = KillTimer(Some(h), w.0);
                push(Ev::Timer);
                pump();
            }
            WM_GETOBJECT => {
                if let Some(r) = crate::uia::answer(h, w, l) {
                    return r;
                }
                return DefWindowProcW(h, m, w, l);
            }
            WAKE => pump(),
            WM_CLOSE => push(Ev::Close),
            WM_DESTROY => {
                crate::uia::forget(id(h));
                one::unmark(id(h));
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

/// Whether enough of the title bar of a remembered place is on some screen to take hold of it.
fn reachable(s: &Spot) -> bool {
    let strip = RECT { left: s.x + 40, top: s.y, right: s.x + s.w.max(120) - 40, bottom: s.y + 32 };
    !unsafe { MonitorFromRect(&strip, MONITOR_DEFAULTTONULL) }.is_invalid()
}

/// Creates the window, not yet shown.
pub fn create(title: &str) -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let class = Kind::Files.class();
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            hInstance: hi.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(hi.into()), PCWSTR(std::ptr::without_provenance(Kind::Files.icon().into()))).unwrap_or_default(),
            ..Default::default()
        };
        // The one before in this process may have done it.
        if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(Error::from_thread());
        }
        let h = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            class,
            &HSTRING::from(title),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            None,
            None,
            Some(hi.into()),
            None,
        )?;
        one::mark(id(h), Kind::Files, title);
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
        // The new frame takes effect only when asked.
        let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        Ok(id(h))
    }
}

/// Shows the window where it was last, or in its first size on the screen Windows chose.
pub fn show(window: isize, saved: Option<Spot>) {
    let h = hwnd(window);
    unsafe {
        let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        match saved.filter(reachable) {
            Some(s) => {
                place.rcNormalPosition = RECT { left: s.x, top: s.y, right: s.x + s.w, bottom: s.y + s.h };
                place.showCmd = if s.maximised { SW_SHOWMAXIMIZED.0 as u32 } else { SW_SHOWNORMAL.0 as u32 };
                let _ = SetWindowPlacement(h, &place);
            }
            None => {
                let k = dpi(h) as f32 / 96.0;
                let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info);
                let a = info.rcWork;
                let (w, ht) = (((1180.0 * k) as i32).min(a.right - a.left), ((720.0 * k) as i32).min(a.bottom - a.top));
                let _ = SetWindowPos(h, None, a.left + (a.right - a.left - w) / 2, a.top + (a.bottom - a.top - ht) / 2, w, ht, SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = ShowWindow(h, SW_SHOWNORMAL);
            }
        }
        smooth_platform::util::foreground(h);
    }
}

/// Where the window is, to be remembered.
pub fn placement(window: isize) -> Option<Spot> {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd(window), &mut p) }.ok()?;
    let r = p.rcNormalPosition;
    let maximised = p.showCmd == SW_SHOWMAXIMIZED.0 as u32 || p.flags.contains(WPF_RESTORETOMAXIMIZED);
    Some(Spot { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top, maximised })
}

pub fn save_placement(window: isize) {
    if let Some(s) = placement(window) {
        look::save("window.txt", &s.text());
    }
}

pub fn scale(window: isize) -> f32 {
    dpi(hwnd(window)) as f32 / 96.0
}
pub fn client_size(window: isize) -> (i32, i32) {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd(window), &mut r);
    }
    (r.right, r.bottom)
}
/// The screen position of a point of the client area.
pub fn to_screen(window: isize, x: i32, y: i32) -> (i32, i32) {
    let mut p = POINT { x, y };
    unsafe {
        let _ = ClientToScreen(hwnd(window), &mut p);
    }
    (p.x, p.y)
}
pub fn minimise(window: isize) {
    unsafe {
        let _ = ShowWindow(hwnd(window), SW_MINIMIZE);
    }
}
pub fn toggle_maximise(window: isize) {
    let h = hwnd(window);
    unsafe {
        let _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
    }
}
pub fn set_title(window: isize, title: &str) {
    unsafe {
        let _ = SetWindowTextW(hwnd(window), &HSTRING::from(title));
    }
}
pub fn set_dark(window: isize, dark: bool) {
    let on = BOOL::from(dark);
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd(window), DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as _, 4);
    }
}
/// One `Timer` event in `ms` milliseconds; a new one replaces the one waiting.
pub fn timer(window: isize, ms: u32) {
    unsafe {
        SetTimer(Some(hwnd(window)), 1, ms, None);
    }
}
pub fn destroy(window: isize) {
    unsafe {
        let _ = DestroyWindow(hwnd(window));
    }
}
/// How far the mouse moves before a press becomes a drag, in pixels.
pub fn drag_distance() -> i32 {
    unsafe { GetSystemMetrics(SM_CXDRAG) }.max(2)
}
pub fn wheel_lines() -> u32 {
    let mut n = 3u32;
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some(&mut n as *mut u32 as _), Default::default());
    }
    n
}
