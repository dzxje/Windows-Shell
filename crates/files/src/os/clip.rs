//! Files and text on the clipboard, the way Explorer puts them there, so that either can paste the other's.
use super::util::{hwnd, text, wide};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Copy,
    /// Pasting moves.
    Cut,
}

struct Open;
impl Open {
    fn new(owner: isize) -> Option<Open> {
        // Another program may be holding it for a moment.
        for _ in 0..8 {
            if unsafe { OpenClipboard(Some(hwnd(owner))) }.is_ok() {
                return Some(Open);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        None
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// A block of memory with these bytes in it, for the clipboard to own.
fn block(data: &[u8]) -> Option<HGLOBAL> {
    unsafe {
        let g = GlobalAlloc(GMEM_MOVEABLE, data.len()).ok()?;
        let p = GlobalLock(g) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(g));
            return None;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        let _ = GlobalUnlock(g);
        Some(g)
    }
}
fn put(format: u32, data: &[u8]) -> bool {
    let Some(g) = block(data) else { return false };
    unsafe {
        let ok = SetClipboardData(format, Some(HANDLE(g.0))).is_ok();
        if !ok {
            let _ = GlobalFree(Some(g));
        }
        ok
    }
}
fn effect_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
}
/// `DROPFILES`: the names start at byte 20, are wide, and end with a double zero.
fn drop_files(paths: &[String]) -> Vec<u8> {
    let mut b = vec![0u8; 20];
    b[0] = 20;
    b[16] = 1;
    b.extend(paths.iter().flat_map(wide).chain([0]).flat_map(u16::to_le_bytes));
    b
}
fn names(d: HDROP) -> Vec<String> {
    unsafe {
        let n = DragQueryFileW(d, u32::MAX, None);
        (0..n)
            .map(|i| {
                let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
                DragQueryFileW(d, i, Some(&mut b));
                text(&b)
            })
            .collect()
    }
}
fn effect_bytes(e: Effect) -> [u8; 4] {
    // Explorer offers a copy or a link, and for cut a move.
    let v = if e == Effect::Cut { DROPEFFECT_MOVE.0 } else { DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0 };
    v.to_le_bytes()
}
fn effect_of(bytes: Option<&[u8]>) -> Effect {
    let v = bytes.and_then(|b| b.get(..4)).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if v & DROPEFFECT_MOVE.0 != 0 {
        Effect::Cut
    } else {
        Effect::Copy
    }
}

/// `owner` must be a window: Windows takes nothing from nobody.
pub fn put_files(owner: isize, paths: &[String], effect: Effect) -> bool {
    if paths.is_empty() || owner == 0 {
        return false;
    }
    let Some(_open) = Open::new(owner) else { return false };
    if unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    put(CF_HDROP.0 as u32, &drop_files(paths)) && put(effect_format(), &effect_bytes(effect))
}

pub fn put_text(owner: isize, t: &str) -> bool {
    if owner == 0 {
        return false;
    }
    let Some(_open) = Open::new(owner) else { return false };
    if unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    put(CF_UNICODETEXT.0 as u32, &wide(t).into_iter().flat_map(u16::to_le_bytes).collect::<Vec<_>>())
}

/// The text on the clipboard, for pasting into a field.
pub fn text_of(owner: isize) -> Option<String> {
    let _open = Open::new(owner)?;
    unsafe {
        let h = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
        let g = HGLOBAL(h.0);
        let p = GlobalLock(g) as *const u16;
        if p.is_null() {
            return None;
        }
        let out = text(std::slice::from_raw_parts(p, GlobalSize(g) / 2));
        let _ = GlobalUnlock(g);
        Some(out)
    }
}

/// The files on the clipboard and what pasting them means.
pub fn files(owner: isize) -> Option<(Vec<String>, Effect)> {
    let _open = Open::new(owner)?;
    unsafe {
        let paths = names(HDROP(GetClipboardData(CF_HDROP.0 as u32).ok()?.0));
        let effect = GetClipboardData(effect_format()).ok().and_then(|h| {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u8;
            if p.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts(p, GlobalSize(g)).to_vec();
            let _ = GlobalUnlock(g);
            Some(v)
        });
        (!paths.is_empty()).then(|| (paths, effect_of(effect.as_deref())))
    }
}

pub fn can_paste() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_ok()
}

/// After cut files were moved, so that they are not offered again.
pub fn clear(owner: isize) {
    if let Some(_open) = Open::new(owner) {
        unsafe {
            let _ = EmptyClipboard();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // The clipboard belongs to the whole machine, so the tests only look at what would go on it.
    #[test]
    fn windows_reads_the_list_of_files() {
        let paths = vec![r"C:\Ảnh\một.jpg".to_string(), r"C:\two words.txt".to_string()];
        let g = block(&drop_files(&paths)).unwrap();
        unsafe {
            let p = GlobalLock(g);
            assert_eq!(names(HDROP(g.0)), paths);
            assert!(!p.is_null());
            let _ = GlobalUnlock(g);
            let _ = GlobalFree(Some(g));
        }
    }
    #[test]
    fn cut_and_copy_are_told_apart() {
        for e in [Effect::Copy, Effect::Cut] {
            assert_eq!(effect_of(Some(&effect_bytes(e))), e);
        }
        assert_eq!(effect_of(None), Effect::Copy);
        assert_eq!(effect_of(Some(&[2])), Effect::Copy);
        assert!(!put_files(0, &["x".into()], Effect::Copy) && !put_text(0, "x"));
    }
}
