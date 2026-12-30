//! The window: a normal one with a frame of its own, so moving, snapping and resizing stay with Windows.
//!
//! A window procedure only writes down what happened. The program reads it when nothing else is in the middle.
use crate::{chrome, uia};
use smooth_platform::one::{self, Kind};
use smooth_platform::util;
use std::any::Any;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Something is waiting in the receiver of the program.
pub const NEWS: u32 = WM_APP + 1;
/// Something was put in the queue from outside the window procedure.
const WAKE: u32 = WM_APP + 2;
const TIMER: usize = 1;
const ONCE: usize = 2;

pub enum Ev {
    Move(f32, f32),
    Leave,
    /// With `true` it is the second click of two.
    Press(f32, f32, bool),
    Release(f32, f32),
    /// The right button was let go.
    Right(f32, f32),
    /// The mouse was taken away. Also comes just before the `Release` of an ordinary click.
    Lost,
    /// Notches, away from the user is positive.
    Wheel(f32),
    /// With Ctrl, with Shift.
    Key(VIRTUAL_KEY, bool, bool),
    Char(u16),
    /// The second since the last one, while [`tick`] is on.
    Tick,
    /// The time asked for with [`once`] is up.
    Once,
    News,
    Size,
    Look,
    Display,
    /// The window came to the front or left it.
    Active(bool),
    /// A screen reader asks for what a click would do.
    Invoke(Rc<dyn Any>),
    /// A screen reader puts the keyboard somewhere.
    Focus(Rc<dyn Any>),
}

pub trait Program {
    fn on(&mut self, ev: Ev);
    /// Paints again if something changed.
    fn paint(&mut self);
    /// Something to click is there, so the window is not moved by it.
    fn covers(&self, x: f32, y: f32) -> bool;
}

thread_local! {
    static PROGRAM: RefCell<Option<Box<dyn Program>>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
}

/// Windows calls back in the middle of things. What comes then waits until the current thing is done.
pub fn send(ev: Ev) {
    QUEUE.with(|q| q.borrow_mut().push_back(ev));
    drain();
}

fn drain() {
    PROGRAM.with(|a| {
        let Ok(mut a) = a.try_borrow_mut() else { return };
        let Some(program) = a.as_mut() else { return };
        while let Some(e) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
            program.on(e);
        }
        program.paint();
    });
}

/// For calls that must return before anything happens, such as those of screen readers.
pub(crate) fn post(h: HWND, ev: Ev) {
    QUEUE.with(|q| q.borrow_mut().push_back(ev));
    let _ = unsafe { PostMessageW(Some(h), WAKE, WPARAM(0), LPARAM(0)) };
}

/// Shows the window and runs until it is closed. The program is dropped before this returns.
pub fn run(h: HWND, program: Box<dyn Program>) {
    PROGRAM.with(|a| *a.borrow_mut() = Some(program));
    unsafe {
        let _ = ShowWindow(h, SW_SHOWNORMAL);
        util::foreground(h);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // Still there only if the program broke down.
    let _ = unsafe { DestroyWindow(h) };
    drop(PROGRAM.with(|a| a.borrow_mut().take()));
}

fn covers(x: f32, y: f32) -> bool {
    PROGRAM.with(|a| a.try_borrow().is_ok_and(|a| a.as_ref().is_some_and(|a| a.covers(x, y))))
}

pub fn scale(h: HWND) -> f32 {
    (unsafe { GetDpiForWindow(h) }).max(96) as f32 / 96.0
}

/// What a program says about its window. Sizes are in DIPs.
pub struct Class {
    pub kind: Kind,
    pub least: (f32, f32),
    pub first: (f32, f32),
}

thread_local! {
    static LEAST: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 0.0)) };
}

pub fn create(class: &Class, title: &str) -> Result<HWND> {
    LEAST.set(class.least);
    unsafe {
        let module = GetModuleHandleW(None)?.into();
        // The one the build put into the program, if it did.
        let icon = LoadIconW(Some(module), PCWSTR(std::ptr::without_provenance(class.kind.icon().into()))).unwrap_or_default();
        let class_of =
            WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: module, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: icon, lpszClassName: class.kind.class(), ..Default::default() };
        // The one before in this process may have done it.
        if RegisterClassW(&class_of) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(Error::from_thread());
        }
        let h = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            class.kind.class(),
            &HSTRING::from(title),
            WS_OVERLAPPEDWINDOW & !WS_SYSMENU,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            100,
            100,
            None,
            None,
            Some(module),
            None,
        )?;
        one::mark(h.0 as isize, class.kind, title);
        let k = scale(h);
        let mut at = RECT::default();
        GetWindowRect(h, &mut at)?;
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut w, mut t) = ((class.first.0 * k) as i32, (class.first.1 * k) as i32);
        if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
            let a = m.rcWork;
            (w, t) = (w.min(a.right - a.left), t.min(a.bottom - a.top));
            at.left = at.left.min(a.right - w).max(a.left);
            at.top = at.top.min(a.bottom - t).max(a.top);
        }
        SetWindowPos(h, None, at.left, at.top, w, t, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED)?;
        Ok(h)
    }
}

/// Dark or light frame, and what shines through.
pub fn dress(h: HWND, dark: bool, clear: bool) {
    unsafe {
        let set = |what: DWMWINDOWATTRIBUTE, v: i32| {
            let _ = DwmSetWindowAttribute(h, what, &v as *const _ as _, 4);
        };
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, dark as i32);
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
        set(DWMWA_SYSTEMBACKDROP_TYPE, if clear { DWMSBT_TRANSIENTWINDOW.0 } else { DWMSBT_NONE.0 });
        let all = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
        let _ = DwmExtendFrameIntoClientArea(h, &all);
    }
}

pub fn size(h: HWND) -> (f32, f32) {
    let mut r = RECT::default();
    let _ = unsafe { GetClientRect(h, &mut r) };
    let k = scale(h);
    (r.right as f32 / k, r.bottom as f32 / k)
}

/// Whether anybody can see it: not minimised, and not on another desktop.
pub fn seen(h: HWND) -> bool {
    unsafe {
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        cloaked == 0 && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool()
    }
}

pub fn tick(h: HWND, on: bool) {
    unsafe {
        if on {
            SetTimer(Some(h), TIMER, 1000, None);
        } else {
            let _ = KillTimer(Some(h), TIMER);
        }
    }
}

/// One `Ev::Once` after that many milliseconds. A second call starts the wait again.
pub fn once(h: HWND, ms: u32) {
    unsafe { SetTimer(Some(h), ONCE, ms, None) };
}

fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

/// How far the frame reaches over the edge of the screen when maximised.
fn frame_width(h: HWND) -> i32 {
    unsafe {
        let d = GetDpiForWindow(h);
        GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d)
    }
}

fn on_maximize(h: HWND, x: f32, y: f32) -> bool {
    chrome::maximize_button(size(h).0).contains(x, y)
}

/// Whether the pointer is still on this window. Going between the green button, which is part of the frame, and its
/// neighbours, which are not, Windows says that the pointer left; a move on the other side follows, so nothing is lost
/// by not believing it.
fn still_over(h: HWND) -> bool {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p).is_ok() && WindowFromPoint(p) == h }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    one::caught(msg, || unsafe { answer(h, msg, wp, lp) }).unwrap_or_default()
}

unsafe fn answer(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let low = |v: isize| (v & 0xffff) as i16 as i32;
    let high = |v: isize| ((v >> 16) & 0xffff) as i16 as i32;
    let client = || (low(lp.0) as f32 / scale(h), high(lp.0) as f32 / scale(h));
    let screen = || {
        let mut p = POINT { x: low(lp.0), y: high(lp.0) };
        let _ = unsafe { ScreenToClient(h, &mut p) };
        (p.x as f32 / scale(h), p.y as f32 / scale(h))
    };
    let track = |more: TRACKMOUSEEVENT_FLAGS| {
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | more, hwndTrack: h, dwHoverTime: 0 };
        let _ = unsafe { TrackMouseEvent(&mut t) };
    };
    let button = wp.0 as u32 == HTMAXBUTTON;
    unsafe {
        match msg {
            WM_NCCALCSIZE if wp.0 != 0 => {
                // Left, right and bottom keep their invisible frame for resizing; the top is ours.
                let p = &mut *(lp.0 as *mut NCCALCSIZE_PARAMS);
                let top = p.rgrc[0].top;
                let r = DefWindowProcW(h, msg, wp, lp);
                p.rgrc[0].top = top + if IsZoomed(h).as_bool() { frame_width(h) } else { 0 };
                return r;
            }
            WM_NCHITTEST => {
                let r = DefWindowProcW(h, msg, wp, lp);
                if r.0 != HTCLIENT as isize {
                    return r;
                }
                let (x, y) = screen();
                let (edge, k) = (frame_width(h) as f32, scale(h));
                if y * k < edge && !IsZoomed(h).as_bool() {
                    let corner = if x * k < edge {
                        HTTOPLEFT
                    } else if (size(h).0 - x) * k <= edge {
                        HTTOPRIGHT
                    } else {
                        HTTOP
                    };
                    return LRESULT(corner as isize);
                }
                if on_maximize(h, x, y) {
                    return LRESULT(HTMAXBUTTON as isize);
                }
                return LRESULT(if y < chrome::BAR && !covers(x, y) { HTCAPTION } else { HTCLIENT } as isize);
            }
            // The maximise button belongs to the frame, so that Windows shows its layouts there.
            WM_NCMOUSEMOVE => {
                track(TME_NONCLIENT);
                let (x, y) = screen();
                send(Ev::Move(x, y));
                if button {
                    return LRESULT(0);
                }
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if button => {
                let (x, y) = screen();
                send(Ev::Press(x, y, false));
                return LRESULT(0);
            }
            WM_NCLBUTTONUP if button => {
                let (x, y) = screen();
                send(Ev::Release(x, y));
                return LRESULT(0);
            }
            WM_NCMOUSELEAVE | WM_MOUSELEAVE => {
                if !still_over(h) {
                    send(Ev::Leave);
                }
            }
            WM_MOUSEMOVE => {
                track(Default::default());
                let (x, y) = client();
                send(Ev::Move(x, y));
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                SetCapture(h);
                let (x, y) = client();
                send(Ev::Press(x, y, msg == WM_LBUTTONDBLCLK));
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let (x, y) = client();
                send(Ev::Release(x, y));
            }
            WM_RBUTTONUP => {
                let (x, y) = client();
                send(Ev::Right(x, y));
            }
            WM_CAPTURECHANGED => send(Ev::Lost),
            WM_MOUSEWHEEL => send(Ev::Wheel(high(wp.0 as isize) as f32 / 120.0)),
            WM_KEYDOWN => send(Ev::Key(VIRTUAL_KEY(wp.0 as u16), held(VK_CONTROL), held(VK_SHIFT))),
            WM_CHAR => send(Ev::Char(wp.0 as u16)),
            WM_TIMER if wp.0 == ONCE => {
                let _ = KillTimer(Some(h), ONCE);
                send(Ev::Once);
            }
            WM_TIMER => send(Ev::Tick),
            // Passed on to Windows as well, which is what gives the window the keyboard.
            WM_ACTIVATE => send(Ev::Active(wp.0 & 0xffff != WA_INACTIVE as usize)),
            NEWS => send(Ev::News),
            WAKE => drain(),
            WM_SIZE => send(Ev::Size),
            WM_DPICHANGED => {
                let r = *(lp.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                send(Ev::Size);
            }
            WM_GETMINMAXINFO => {
                let m = &mut *(lp.0 as *mut MINMAXINFO);
                let k = scale(h);
                let least = LEAST.get();
                m.ptMinTrackSize = POINT { x: (least.0 * k) as i32, y: (least.1 * k) as i32 };
                return LRESULT(0);
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => send(Ev::Look),
            WM_DISPLAYCHANGE => send(Ev::Display),
            WM_GETOBJECT => {
                if let Some(r) = uia::answer(h, wp, lp) {
                    return r;
                }
            }
            WM_PAINT => {
                let _ = ValidateRect(Some(h), None);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_DESTROY => {
                uia::forget(h);
                one::unmark(h.0 as isize);
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(h, msg, wp, lp)
    }
}
