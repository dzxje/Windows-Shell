//! Answers what programs ask of the taskbar about bars at the edges of the screens, when there is no Explorer to ask.
use crate::util;
use smooth_core::appbar::{Area, Bars};
use std::sync::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The fields of `APPBARDATA`, whatever way they came.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ask {
    pub window: isize,
    pub message: u32,
    pub edge: u32,
    pub area: Area,
    pub param: isize,
}

static BARS: Mutex<Option<Bars>> = Mutex::new(None);
/// What was last set for each screen, so that only a change is passed on.
static WORK: Mutex<Vec<(Area, Area)>> = Mutex::new(vec![]);

fn with<T>(f: impl FnOnce(&mut Bars) -> T) -> T {
    f(BARS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert_default())
}
/// The main one first.
fn screens() -> Vec<Area> {
    let mut all = util::monitors();
    all.sort_by_key(|m| !m.primary);
    all.iter().map(|m| [m.x, m.y, m.x + m.w, m.y + m.h]).collect()
}
fn area(r: &RECT) -> Area {
    [r.left, r.top, r.right, r.bottom]
}

/// Does what `ABM_…` asks for. The answer, and whether `ask` was changed and has to go back.
pub fn answer(what: u32, ask: &mut Ask) -> (isize, bool) {
    let screens = screens();
    // Only these two say which screen they mean.
    let at = matches!(what, ABM_GETAUTOHIDEBAREX | ABM_SETAUTOHIDEBAREX).then_some(ask.area);
    match what {
        ABM_NEW => (with(|b| b.add(ask.window, ask.message)) as isize, false),
        ABM_REMOVE => {
            if with(|b| b.remove(ask.window)) {
                changed(ask.window);
            }
            (1, false)
        }
        ABM_QUERYPOS => {
            ask.area = with(|b| b.ask(ask.window, ask.edge, ask.area, &screens));
            (1, true)
        }
        ABM_SETPOS => {
            let (got, new) = with(|b| b.set(ask.window, ask.edge, ask.area, &screens));
            ask.area = got;
            if new {
                changed(ask.window);
            }
            (1, true)
        }
        // Ours is always in view, and there is no other.
        ABM_GETSTATE => (ABS_ALWAYSONTOP as isize, false),
        ABM_GETAUTOHIDEBAR | ABM_GETAUTOHIDEBAREX => (with(|b| b.hiding(ask.edge, at, &screens)), false),
        ABM_SETAUTOHIDEBAR | ABM_SETAUTOHIDEBAREX => (with(|b| b.hide(ask.window, ask.edge, at, ask.param != 0, &screens)) as isize, false),
        ABM_ACTIVATE | ABM_WINDOWPOSCHANGED => (1, false),
        _ => (0, false),
    }
}

/// Sets what the screens have left, and tells the other bars. Nobody is waited for: this may run while they wait for us.
fn changed(by: isize) {
    apply();
    for (window, message) in with(|b| b.others(by)) {
        let _ = unsafe { PostMessageW(Some(util::hwnd(window)), message, WPARAM(ABN_POSCHANGED as usize), LPARAM(0)) };
    }
}
/// Also for when the screens have changed, and once at the start: whoever was the shell before may have left something else.
pub fn apply() {
    // The screens belong to somebody else in a test.
    if util::var("TEST").is_some() {
        return;
    }
    let screens = screens();
    let work: Vec<(Area, Area)> = screens.iter().copied().zip(with(|b| b.work(&screens))).collect();
    let mut last = WORK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for (screen, free) in &work {
        let mut r = RECT { left: free[0], top: free[1], right: free[2], bottom: free[3] };
        // Windows goes by the screen that this rectangle is on.
        let now = unsafe {
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut m).as_bool().then(|| area(&m.rcWork))
        };
        if now != Some(*free) || !last.contains(&(*screen, *free)) {
            // Sent by a thread of its own: it waits for every window there is.
            util::thread("work area", move || unsafe {
                let _ = SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut r as *mut _ as _), SPIF_SENDCHANGE);
            });
        }
    }
    *last = work;
}
/// Now and then: a program that ended without a word leaves its place.
pub fn tidy() {
    if with(|b| b.tidy(|w| unsafe { IsWindow(Some(util::hwnd(w))).as_bool() })) {
        changed(0);
    }
}
/// Bars that slide away learn when a window fills the screen, and when that is over.
pub fn fullscreen(on: bool) {
    for (window, message) in with(|b| b.others(0)) {
        let _ = unsafe { PostMessageW(Some(util::hwnd(window)), message, WPARAM(ABN_FULLSCREENAPP as usize), LPARAM(on as isize)) };
    }
}
