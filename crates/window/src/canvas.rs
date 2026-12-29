//! What a program needs around its window: the thread's queue, something to paint on, typed characters and the small files
//! in which it remembers a choice.
use crate::win;
use smooth_compose::{Gfx, Layer, Painter};
use std::path::PathBuf;
use std::rc::Rc;
use windows::core::{Interface, Result};
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::{HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

/// Call first on the thread that paints. The queue it returns has to live as long as the thread.
pub fn start_thread() -> Result<DispatcherQueueController> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })
    }
}

pub struct Canvas {
    pub gfx: Rc<Gfx>,
    layer: Layer,
    _target: DesktopWindowTarget,
}

impl Canvas {
    pub fn new(h: HWND) -> Result<Canvas> {
        let gfx = Gfx::new()?;
        let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, false)? };
        let layer = gfx.layer()?;
        target.SetRoot(&layer.visual)?;
        Ok(Canvas { gfx, layer, _target: target })
    }
    /// The whole window at its size now.
    pub fn paint(&self, h: HWND, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        let (w, t) = win::size(h);
        self.layer.paint(w, t, win::scale(h), draw)
    }
}

/// Joins the two halves in which a character beyond the basic plane arrives.
#[derive(Default)]
pub struct Typed(Option<u16>);

impl Typed {
    pub fn take(&mut self, c: u16) -> Option<char> {
        match (self.0.take(), c) {
            (_, 0xd800..=0xdbff) => {
                self.0 = Some(c);
                None
            }
            (Some(a), _) => char::decode_utf16([a, c]).next().and_then(|r| r.ok()),
            (None, _) => char::from_u32(c as u32),
        }
    }
}

/// The text on the clipboard.
pub fn pasted() -> Option<String> {
    const TEXT: u32 = 13;
    unsafe {
        OpenClipboard(None).ok()?;
        let text = GetClipboardData(TEXT).ok().and_then(|h| {
            let h = HGLOBAL(h.0);
            let p = GlobalLock(h) as *const u16;
            if p.is_null() {
                return None;
            }
            // Never past what was put there, should the end be missing.
            let all = std::slice::from_raw_parts(p, GlobalSize(h) / 2);
            let end = all.iter().position(|&c| c == 0).unwrap_or(all.len());
            let text = String::from_utf16_lossy(&all[..end]);
            let _ = GlobalUnlock(h);
            Some(text)
        });
        let _ = CloseClipboard();
        text
    }
}

/// `%LOCALAPPDATA%\WindowsShell\<name>`.
pub fn kept(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("WindowsShell").join(name))
}
/// Whether English was chosen last time. Vietnamese unless the file says otherwise.
pub fn kept_english(name: &str) -> bool {
    kept(name).and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|s| s.trim() == "en")
}
pub fn keep_language(name: &str, english: bool) {
    if let Some(f) = kept(name) {
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(f, if english { "en" } else { "vi" });
    }
}
