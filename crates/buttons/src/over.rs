//! The patches. Windows' own calls come back here in the middle of others, so they only note what happened; `work` does the rest,
//! one thing after the other. This thread must never wait: a patch belongs to its window, and Windows ties the two threads' input.
use buttons::{name_of, paint, skips, Kind, Look, HOST, SKIP_FILE};
use smooth_platform::util;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;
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
    /// Another window has the keyboard.
    Front(isize),
    /// These are about a patch.
    Pointer(isize, i32),
    Leave(isize),
    Down(isize, i32),
    Up(isize, i32),
    Tick(isize),
    Dead(isize),
    /// Colours, contrast or screens changed.
    Settings,
    /// The program of this patch keeps its own buttons from now on.
    Skip(isize),
}

thread_local! {
    static EVENTS: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn hwnd(h: isize) -> HWND {
    HWND(h as _)
}
fn id(h: HWND) -> isize {
    h.0 as isize
}

struct Patch {
    window: isize,
    target: isize,
    thread: u32,
    /// Of the window, when the place was last worked out.
    size: (i32, i32),
    /// Where the buttons are, from the right and the top edge of the window.
    inset: (i32, i32),
    w: i32,
    scale: f32,
    /// The title bar beside the buttons. Empty until it could be seen.
    column: Vec<u32>,
    look: Look,
    /// Until when it is pressed on the button it began on.
    pressed: Option<Kind>,
    shown: bool,
    looks: usize,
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
}

fn list() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?).join("WindowsShell").join(SKIP_FILE))
}

fn push(e: Ev) {
    EVENTS.with_borrow_mut(|q| {
        // A window that is dragged moves many times before we look; only where it is now matters.
        // And every patch hears of new settings.
        if matches!((q.back(), &e), (Some(Ev::Moved(a)), Ev::Moved(b)) if a == b) || matches!((q.back(), &e), (Some(Ev::Settings), Ev::Settings)) {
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
    if h.is_invalid() || object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    let h = id(h);
    push(match event {
        EVENT_OBJECT_LOCATIONCHANGE => Ev::Moved(h),
        EVENT_OBJECT_HIDE | EVENT_OBJECT_CLOAKED | EVENT_SYSTEM_MINIMIZESTART => Ev::Away(h),
        EVENT_SYSTEM_FOREGROUND => Ev::Front(h),
        _ => Ev::Here(h),
    });
    work();
}

fn x_of(l: LPARAM) -> i32 {
    l.0 as i16 as i32
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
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
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_THEMECHANGED => push(Ev::Settings),
        // It goes together with the window it belongs to.
        WM_NCDESTROY => push(Ev::Dead(me)),
        _ => return DefWindowProcW(h, m, w, l),
    }
    work();
    LRESULT(0)
}

unsafe extern "system" fn host(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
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

/// A window with a title bar that has buttons, on show now. Ours have none of the kind.
fn has_buttons(h: HWND) -> bool {
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongW(h, GWL_STYLE) as u32);
        let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        style.contains(WS_CAPTION | WS_SYSMENU | WS_VISIBLE) && !style.contains(WS_CHILD) && !ex.contains(WS_EX_TOOLWINDOW) && !ex.contains(WS_EX_LAYOUTRTL) && cloaked == 0 && !IsIconic(h).as_bool()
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
                    p.hide();
                }
            }
            Ev::Front(h) => {
                self.here(h);
                let before = std::mem::replace(&mut self.front, h);
                for t in [before, h] {
                    if let Some(p) = self.patches.get_mut(&t) {
                        p.look.front = t == h;
                        p.look_soon();
                        p.show();
                    }
                }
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
            Ev::Skip(patch) => self.keep_own(patch),
            Ev::Tick(patch) => {
                let Some(t) = self.target_of(patch) else { return };
                self.patches.get_mut(&t).unwrap().size = (0, 0);
                self.place(t);
                if let Some(p) = self.patches.get_mut(&t) {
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
        if self.contrast || !has_buttons(target) || bounds(target).is_none() {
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
        let p = Patch {
            window: id(window),
            target: h,
            thread,
            size: (0, 0),
            inset: (0, 0),
            w: 0,
            scale: 1.0,
            column: vec![],
            look: Look { front: h == self.front, ..Look::default() },
            pressed: None,
            shown: false,
            looks: 0,
            painted: None,
        };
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
        if contrast || !has_buttons(hwnd(h)) || !p.follow() {
            p.hide();
        } else {
            p.show();
        }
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
        // Not there any more if its window took it along.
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
        // Belonging to its window it stays right above it, is hidden along with it, and goes when it goes.
        let h = CreateWindowExW(ex, PATCH, w!(""), WS_POPUP, 0, 0, 1, 1, Some(target), None, Some(module.into()), None)?;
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
    /// Goes where the buttons are now. `false` if there are none.
    fn follow(&mut self) -> bool {
        let t = hwnd(self.target);
        let mut r = RECT::default();
        if unsafe { GetWindowRect(t, &mut r) }.is_err() {
            return false;
        }
        let size = (r.right - r.left, r.bottom - r.top);
        if size != self.size {
            let Some(b) = bounds(t) else { return false };
            let style = WINDOW_STYLE(unsafe { GetWindowLongW(t, GWL_STYLE) } as u32);
            self.size = size;
            self.scale = unsafe { GetDpiForWindow(t) }.max(96) as f32 / 96.0;
            self.look.maximised = unsafe { IsZoomed(t) }.as_bool();
            self.look.minimise = style.contains(WS_MINIMIZEBOX);
            self.look.zoom = style.contains(WS_MAXIMIZEBOX);
            // The line around the window stays free.
            let line = if self.look.maximised { 0 } else { 1 };
            let h = (b.bottom - b.top - line).max(1) as usize;
            (self.inset, self.w) = ((size.0 - b.left, b.top + line), b.right - b.left - line);
            if h != self.column.len() {
                self.column.clear();
                self.look_soon();
            }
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
        if self.column.is_empty() || self.w <= 0 {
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
            unsafe {
                let (me, t) = (hwnd(self.window), hwnd(self.target));
                let _ = ShowWindow(me, SW_SHOWNA);
                // Right above its window, wherever that is, also among those that are always on top.
                let above = GetWindow(t, GW_HWNDPREV).ok().filter(|h| *h != me).unwrap_or(HWND_TOP);
                let _ = SetWindowPos(me, Some(above), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
            }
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
            return;
        }
        if let Some(c) = read(x, y, h as i32) {
            self.column = c;
        }
    }
    fn look_height(&self) -> usize {
        bounds(hwnd(self.target)).map_or(0, |b| (b.bottom - b.top - i32::from(!self.look.maximised)).max(0) as usize)
    }

    fn pointer(&mut self, x: i32) {
        if !std::mem::replace(&mut self.look.over, true) {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd(self.window), dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut t) };
        }
        self.look.down = self.pressed.filter(|k| self.look.at(x, self.w, self.scale) == Some(*k));
        self.show();
    }

    fn down(&mut self, x: i32) {
        let t = hwnd(self.target);
        self.pressed = self.look.at(x, self.w, self.scale);
        self.look.down = self.pressed;
        unsafe {
            if self.pressed.is_some() {
                SetCapture(hwnd(self.window));
            } else {
                // Beside the buttons it is the title bar: the window can be taken there.
                let _ = SetForegroundWindow(t);
                let _ = PostMessageW(Some(t), WM_SYSCOMMAND, WPARAM(SC_MOVE as usize | HTCAPTION as usize), LPARAM(0));
            }
        }
        self.show();
    }

    fn up(&mut self, x: i32) {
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
        let _one = CreateMutexW(None, true, w!("WindowsShellButtons"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        let name = HSTRING::from(HOST);
        for (class, f) in [(PCWSTR(name.as_ptr()), host as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT), (PATCH, proc)] {
            let c = WNDCLASSW { lpfnWndProc: Some(f), hInstance: module, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            if RegisterClassW(&c) == 0 {
                return Err(Error::from_thread());
            }
        }
        CreateWindowExW(WS_EX_TOOLWINDOW, &name, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None)?;
        STATE.with_borrow_mut(|s| {
            s.contrast = contrast();
            s.front = id(GetForegroundWindow());
            s.skip = list().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| skips(&t)).unwrap_or_default();
        });
        for (a, b) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            SetWinEventHook(a, b, None, Some(heard), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        let _ = EnumWindows(Some(found), LPARAM(0));
        work();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
    }
    Ok(())
}

/// Asks the running one to end and waits a moment for it.
pub fn quit() {
    unsafe {
        let Ok(h) = FindWindowW(&HSTRING::from(HOST), None) else { return };
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let p = OpenProcess(PROCESS_SYNCHRONIZE, false, pid);
        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        let end = Instant::now() + Duration::from_secs(5);
        if let Ok(p) = p {
            WaitForSingleObject(p, 5000);
            let _ = CloseHandle(p);
        }
        while IsWindow(Some(h)).as_bool() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
