//! Files dragged onto the window from other programs, and dragged out of it.
use crate::os::util::{hwnd, text};
use crate::win::{pump, push, Ev, Keys};
use files_core::path;
use std::cell::{Cell, RefCell};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS};

/// The headers have no name for Alt in these flags.
const MK_ALT: u32 = 0x20;
use windows::Win32::UI::Shell::{DragQueryFileW, SHDoDragDrop, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, PostQuitMessage, TranslateMessage, MSG};

thread_local! {
    /// The folder files would go to where the pointer is, for the cursor's sake.
    static INTO: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The window has said so since it was last asked.
    static ANSWERED: Cell<bool> = const { Cell::new(false) };
    /// Files that are only on loan are being fetched.
    static HELD: Cell<bool> = const { Cell::new(false) };
    /// What is being dragged over the window.
    static OVER: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Whether dragged files are on loan: programs such as unpackers write them for the drag alone, and delete them right after.
pub fn on_loan(paths: &[String]) -> bool {
    let temp = std::env::temp_dir().to_string_lossy().to_lowercase();
    let temp = temp.trim_end_matches('\\');
    let within = |p: &String| p.to_lowercase().strip_prefix(temp).is_some_and(|r| r.starts_with('\\'));
    // Mail attachments are lent from the store of the internet.
    paths.iter().any(|p| within(p) || p.to_lowercase().contains(r"\inetcache\"))
}
/// The one who lent files waits for as long as this is so.
pub fn hold(on: bool) {
    HELD.set(on);
}
/// Lets the program go on, and does not return before it has what it was lent.
fn keep_hold() {
    let mut m = MSG::default();
    while HELD.get() {
        unsafe {
            if GetMessageW(&mut m, None, 0, 0).0 <= 0 {
                // The program ends; the loop around this one has to hear of it too.
                PostQuitMessage(m.wParam.0 as i32);
                return HELD.set(false);
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        pump();
    }
}
/// The window says where a drop would go: none where nothing can be dropped.
pub fn set_target(dir: Option<String>) {
    INTO.set(dir);
    ANSWERED.set(true);
}
/// Whether what is being dragged over the window can go into a folder.
pub fn fits(dir: &str, keys: Keys) -> bool {
    OVER.with_borrow(|paths| goes(paths, dir, keys).is_some())
}

fn keys_of(k: MODIFIERKEYS_FLAGS) -> Keys {
    Keys { ctrl: k.0 & MK_CONTROL.0 != 0, shift: k.0 & MK_SHIFT.0 != 0, alt: k.0 & MK_ALT != 0 }
}

fn format() -> FORMATETC {
    FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}

fn files(data: &IDataObject) -> Vec<String> {
    unsafe {
        let Ok(mut medium) = data.GetData(&format()) else { return Vec::new() };
        let drop = HDROP(medium.u.hGlobal.0);
        let n = DragQueryFileW(drop, u32::MAX, None);
        let out = (0..n)
            .map(|i| {
                let mut b = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                DragQueryFileW(drop, i, Some(&mut b));
                text(&b)
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        out
    }
}

/// The drive or share a path is on, in lower case.
fn root(path: &str) -> String {
    let lower = path.to_lowercase();
    match lower.strip_prefix(r"\\") {
        Some(rest) => rest.split('\\').take(2).collect::<Vec<_>>().join("\\"),
        None => lower.chars().take(2).collect(),
    }
}

/// Whether dropping moves, as in Explorer: within a drive it moves, across drives it copies, Ctrl copies and Shift moves.
pub fn moves(from: &str, into: &str, keys: Keys) -> bool {
    if keys.ctrl {
        false
    } else if keys.shift {
        true
    } else {
        root(from) == root(into)
    }
}

/// Whether files let go on a folder would move. None where they cannot go: into themselves, or where they already are.
fn goes(paths: &[String], into: &str, keys: Keys) -> Option<bool> {
    let inside = |p: &String| path::same(p, into) || into.to_lowercase().starts_with(&format!("{}\\", p.trim_end_matches('\\').to_lowercase()));
    if paths.iter().any(inside) {
        return None;
    }
    let moving = moves(paths.first()?, into, keys);
    let home = |p: &String| path::parent(p).is_some_and(|d| path::same(&d, into));
    (!moving || !paths.iter().all(home)).then_some(moving)
}

#[implement(IDropTarget)]
struct Target {
    window: isize,
    /// Where the pointer was and what was held when the window was last asked.
    last: Cell<Option<(i32, i32, Keys)>>,
}

impl Target {
    /// Asks the window what is under the pointer. It answers before this returns, unless it is in the middle of something.
    fn look(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL) {
        let mut p = POINT { x: pt.x, y: pt.y };
        unsafe {
            let _ = ScreenToClient(hwnd(self.window), &mut p);
        }
        let now = (p.x, p.y, keys_of(keys));
        if self.last.get() != Some(now) {
            // No answer, no target: an old one could be another folder.
            INTO.take();
            ANSWERED.set(false);
            push(Ev::Over(Some(now)));
            pump();
            self.last.set(ANSWERED.get().then_some(now));
        }
    }
    fn effect(&self, keys: MODIFIERKEYS_FLAGS, out: *mut DROPEFFECT) {
        if out.is_null() {
            return;
        }
        let allowed = unsafe { *out };
        let want = INTO.with_borrow(|into| OVER.with_borrow(|paths| goes(paths, into.as_deref()?, keys_of(keys))));
        let want = want.map(|moving| if moving { DROPEFFECT_MOVE } else { DROPEFFECT_COPY });
        let got = match want {
            Some(e) if allowed.0 & e.0 != 0 => e,
            Some(_) if allowed.0 & DROPEFFECT_COPY.0 != 0 => DROPEFFECT_COPY,
            _ => DROPEFFECT_NONE,
        };
        unsafe { *out = got };
    }
    fn left(&self) {
        OVER.take();
        INTO.take();
        self.last.take();
        push(Ev::Over(None));
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        OVER.set(data.as_ref().map(files).unwrap_or_default());
        self.last.take();
        self.look(keys, pt);
        self.effect(keys, effect);
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.look(keys, pt);
        self.effect(keys, effect);
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.left();
        pump();
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        OVER.set(data.as_ref().map(files).unwrap_or_default());
        // Asked once more, as the list may have changed under a pointer that stood still.
        self.last.take();
        self.look(keys, pt);
        self.effect(keys, effect);
        let into = INTO.with_borrow(|into| into.clone());
        if let Some(into) = into.filter(|_| !effect.is_null() && unsafe { *effect } != DROPEFFECT_NONE) {
            push(Ev::Dropped { paths: OVER.take(), into, moving: unsafe { *effect } == DROPEFFECT_MOVE });
        }
        self.left();
        pump();
        keep_hold();
        // We move the files ourselves, later. A source told "move" would delete them now.
        if !effect.is_null() && unsafe { *effect } == DROPEFFECT_MOVE {
            unsafe { *effect = DROPEFFECT_NONE };
        }
        Ok(())
    }
}

/// The thread must have called `OleInitialize`.
pub fn register(window: isize) -> Result<()> {
    let target: IDropTarget = Target { window, last: Cell::new(None) }.into();
    unsafe { RegisterDragDrop(hwnd(window), &target) }
}
pub fn revoke(window: isize) {
    unsafe {
        let _ = RevokeDragDrop(hwnd(window));
    }
}

/// Drags files out. Returns when they are let go.
pub fn drag_out(window: isize, paths: &[String]) -> Result<()> {
    let data = crate::os::menu::data_object(paths)?;
    unsafe { SHDoDragDrop(Some(hwnd(window)), &data, None::<&IDropSource>, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK)? };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drop_moves_within_a_drive_and_copies_across() {
        let none = Keys { ctrl: false, shift: false, alt: false };
        assert!(moves(r"C:\a\x", r"c:\b", none));
        assert!(!moves(r"C:\a\x", r"D:\b", none));
        assert!(!moves(r"C:\a\x", r"C:\b", Keys { ctrl: true, ..none }));
        assert!(moves(r"C:\a\x", r"D:\b", Keys { shift: true, ..none }));
        assert!(moves(r"\\s\sh\a", r"\\S\SH\b", none));
        assert!(!moves(r"\\s\sh\a", r"\\s\other", none));
    }
    #[test]
    fn files_of_a_moment() {
        let temp = std::env::temp_dir();
        let of = |p: &std::path::Path| on_loan(&[p.to_string_lossy().to_uppercase()]);
        assert!(of(&temp.join(r"7zO12\a.txt")));
        assert!(!of(&temp) && !of(&temp.with_file_name("Temporary").join("a.txt")));
        assert!(on_loan(&[r"C:\Users\an\AppData\Local\Microsoft\Windows\INetCache\Content.Outlook\X\a.pdf".into()]));
    }
    #[test]
    fn nothing_goes_into_itself_or_where_it_already_is() {
        let none = Keys { ctrl: false, shift: false, alt: false };
        let ctrl = Keys { ctrl: true, ..none };
        let of = |p: &[&str], into: &str, k: Keys| goes(&p.iter().map(|p| p.to_string()).collect::<Vec<_>>(), into, k);
        assert_eq!(of(&[r"C:\a\x.txt"], r"C:\a\b", none), Some(true));
        assert_eq!(of(&[r"C:\a\x.txt"], r"C:\a\b", ctrl), Some(false));
        assert_eq!(of(&[r"C:\a\x.txt"], r"D:\b", none), Some(false));
        // Dragged along with the folder it is let go on, or into one of its own.
        assert_eq!(of(&[r"C:\a\x.txt", r"C:\a\B"], r"C:\a\b", none), None);
        assert_eq!(of(&[r"C:\a"], r"C:\a\b\c", ctrl), None);
        assert_eq!(of(&[r"C:\a"], r"C:\ab", none), Some(true));
        // Already there: nothing to move, but a copy can be made.
        assert_eq!(of(&[r"C:\a\x.txt"], r"c:\A", none), None);
        assert_eq!(of(&[r"C:\a\x.txt"], r"C:\a", ctrl), Some(false));
        assert_eq!(of(&[], r"C:\a", none), None);
    }
}
