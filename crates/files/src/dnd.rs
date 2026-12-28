//! Files dragged onto the window from other programs, and dragged out of it.
use crate::os::util::{hwnd, text};
use crate::win::{push, Ev, Keys};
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

thread_local! {
    /// The folder files would go to, as far as is known, for the cursor's sake.
    static INTO: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The window says where a drop would go: none where nothing can be dropped.
pub fn set_target(dir: Option<String>) {
    INTO.set(dir);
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

#[implement(IDropTarget)]
struct Target {
    window: isize,
    /// The drive the dragged files are on.
    from: RefCell<Option<String>>,
    usable: Cell<bool>,
}

impl Target {
    fn effect(&self, keys: MODIFIERKEYS_FLAGS, out: *mut DROPEFFECT) {
        if out.is_null() {
            return;
        }
        let allowed = unsafe { *out };
        let from = self.from.borrow();
        let want = INTO.with_borrow(|into| match (from.as_deref(), into.as_deref()) {
            (Some(f), Some(t)) if self.usable.get() => Some(if moves(f, t, keys_of(keys)) { DROPEFFECT_MOVE } else { DROPEFFECT_COPY }),
            _ => None,
        });
        let got = match want {
            Some(e) if allowed.0 & e.0 != 0 => e,
            Some(_) if allowed.0 & DROPEFFECT_COPY.0 != 0 => DROPEFFECT_COPY,
            _ => DROPEFFECT_NONE,
        };
        unsafe { *out = got };
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let paths = data.as_ref().map(files).unwrap_or_default();
        self.usable.set(!paths.is_empty());
        self.from.replace(paths.first().cloned());
        self.effect(keys, effect);
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.effect(keys, effect);
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.usable.set(false);
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let paths = data.as_ref().map(files).unwrap_or_default();
        self.effect(keys, effect);
        if !effect.is_null() && unsafe { *effect } != DROPEFFECT_NONE && !paths.is_empty() {
            let mut p = POINT { x: pt.x, y: pt.y };
            unsafe {
                let _ = ScreenToClient(hwnd(self.window), &mut p);
            }
            push(Ev::Dropped { paths, x: p.x, y: p.y, keys: keys_of(keys) });
        }
        // We move the files ourselves, later. A source told "move" would delete them now.
        if !effect.is_null() && unsafe { *effect } == DROPEFFECT_MOVE {
            unsafe { *effect = DROPEFFECT_NONE };
        }
        Ok(())
    }
}

/// The thread must have called `OleInitialize`.
pub fn register(window: isize) -> Result<()> {
    let target: IDropTarget = Target { window, from: RefCell::new(None), usable: Cell::new(false) }.into();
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
}
