//! The window: a normal one with a frame of its own, so moving, snapping and resizing stay with Windows.
use crate::app::{self, Ev};
use crate::views::frame;
use crate::worker::NEWS;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The smallest and the first size, in DIPs.
const LEAST: (f32, f32) = (720.0, 460.0);
const FIRST: (f32, f32) = (980.0, 680.0);
const TIMER: usize = 1;

pub fn scale(h: HWND) -> f32 {
    (unsafe { GetDpiForWindow(h) }).max(96) as f32 / 96.0
}

pub fn create(title: &str) -> Result<HWND> {
    unsafe {
        let module = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: module, hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: w!("WindowsShellTasks"), ..Default::default() };
        if RegisterClassW(&class) == 0 {
            return Err(Error::from_thread());
        }
        let h = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            class.lpszClassName,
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
        let k = scale(h);
        let mut at = RECT::default();
        GetWindowRect(h, &mut at)?;
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut w, mut t) = ((FIRST.0 * k) as i32, (FIRST.1 * k) as i32);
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
    frame::maximize_button(size(h).0).contains(x, y)
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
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
                if on_maximize(h, x, y) {
                    return LRESULT(HTMAXBUTTON as isize);
                }
                if y * scale(h) < frame_width(h) as f32 && !IsZoomed(h).as_bool() && x < size(h).0 - 138.0 {
                    return LRESULT(HTTOP as isize);
                }
                return LRESULT(if y < frame::BAR && !app::covers(x, y) { HTCAPTION } else { HTCLIENT } as isize);
            }
            // The maximise button belongs to the frame, so that Windows shows its layouts there.
            WM_NCMOUSEMOVE => {
                track(TME_NONCLIENT);
                let (x, y) = screen();
                app::send(Ev::Move(x, y));
                if button {
                    return LRESULT(0);
                }
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if button => {
                let (x, y) = screen();
                app::send(Ev::Press(x, y, false));
                return LRESULT(0);
            }
            WM_NCLBUTTONUP if button => {
                let (x, y) = screen();
                app::send(Ev::Release(x, y));
                return LRESULT(0);
            }
            WM_NCMOUSELEAVE | WM_MOUSELEAVE => app::send(Ev::Leave),
            WM_MOUSEMOVE => {
                track(Default::default());
                let (x, y) = client();
                app::send(Ev::Move(x, y));
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                SetCapture(h);
                let (x, y) = client();
                app::send(Ev::Press(x, y, msg == WM_LBUTTONDBLCLK));
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let (x, y) = client();
                app::send(Ev::Release(x, y));
            }
            WM_MOUSEWHEEL => app::send(Ev::Wheel(high(wp.0 as isize) as f32 / 120.0)),
            WM_KEYDOWN => app::send(Ev::Key(VIRTUAL_KEY(wp.0 as u16), held(VK_CONTROL), held(VK_SHIFT))),
            WM_CHAR => app::send(Ev::Char(wp.0 as u16)),
            WM_TIMER => app::send(Ev::Tick),
            NEWS => app::send(Ev::News),
            WM_SIZE => app::send(Ev::Size),
            WM_DPICHANGED => {
                let r = *(lp.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                app::send(Ev::Size);
            }
            WM_GETMINMAXINFO => {
                let m = &mut *(lp.0 as *mut MINMAXINFO);
                let k = scale(h);
                m.ptMinTrackSize = POINT { x: (LEAST.0 * k) as i32, y: (LEAST.1 * k) as i32 };
                return LRESULT(0);
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => app::send(Ev::Look),
            WM_DISPLAYCHANGE => app::send(Ev::Display),
            WM_PAINT => {
                let _ = ValidateRect(Some(h), None);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_DESTROY => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(h, msg, wp, lp)
    }
}
