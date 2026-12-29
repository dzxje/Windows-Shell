//! Extracts file and executable icons as premultiplied BGRA pixels.
use std::path::Path;
use windows::core::HSTRING;
use windows::Win32::Foundation::S_OK;
use windows::Win32::Graphics::Gdi::{DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP, HDC};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::UI::Shell::{SHDefExtractIconW, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SMALLICON};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

/// Premultiplied BGRA.
#[derive(Clone, PartialEq)]
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}", self.w, self.h)
    }
}

struct Icon(HICON);

impl Drop for Icon {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DestroyIcon(self.0);
            }
        }
    }
}

struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DeleteObject(self.0.into());
            }
        }
    }
}

struct ScreenDc(HDC);

impl Drop for ScreenDc {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                ReleaseDC(None, self.0);
            }
        }
    }
}

fn from_exe(path: &str, size: u32) -> Option<Icon> {
    let mut h = HICON::default();
    let hr = unsafe { SHDefExtractIconW(&HSTRING::from(path), 0, 0, Some(&mut h), None, size) };
    (hr == S_OK && !h.is_invalid()).then_some(Icon(h))
}

fn from_shell(path: &str, size: u32) -> Option<Icon> {
    let mut info = SHFILEINFOW::default();
    let flags = SHGFI_ICON | if size <= 16 { SHGFI_SMALLICON } else { SHGFI_LARGEICON };
    let ok = unsafe { SHGetFileInfoW(&HSTRING::from(path), FILE_FLAGS_AND_ATTRIBUTES::default(), Some(&mut info), size_of::<SHFILEINFOW>() as u32, flags) };
    (ok != 0 && !info.hIcon.is_invalid()).then_some(Icon(info.hIcon))
}

fn read_bitmap(bmp: HBITMAP) -> Option<Pixels> {
    if bmp.is_invalid() {
        return None;
    }
    let mut bm = BITMAP::default();
    if unsafe { GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some((&mut bm as *mut BITMAP).cast())) } == 0 || bm.bmWidth <= 0 {
        return None;
    }
    let h = bm.bmHeight.checked_abs()?;
    if h == 0 {
        return None;
    }
    let (w, h_u) = (bm.bmWidth as u32, h as u32);
    let len = (w as usize).checked_mul(h_u as usize)?.checked_mul(4)?;
    let mut bgra = vec![0u8; len];
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: bm.bmWidth, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
        ..Default::default()
    };
    let dc = ScreenDc(unsafe { GetDC(None) });
    if dc.0.is_invalid() {
        return None;
    }
    let lines = unsafe { GetDIBits(dc.0, bmp, 0, h_u, Some(bgra.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS) };
    (lines != 0).then_some(Pixels { w, h: h_u, bgra })
}

fn premultiply(bgra: &mut [u8]) {
    for q in bgra.as_chunks_mut::<4>().0 {
        let a = u32::from(q[3]);
        for c in &mut q[..3] {
            *c = (u32::from(*c) * a / 255) as u8;
        }
    }
}

fn to_pixels(icon: &Icon) -> Option<Pixels> {
    let mut info = ICONINFO::default();
    unsafe { GetIconInfo(icon.0, &mut info) }.ok()?;
    let color = Bitmap(info.hbmColor);
    let mask = Bitmap(info.hbmMask);
    if !color.0.is_invalid() {
        let mut p = read_bitmap(color.0)?;
        if p.bgra.as_chunks::<4>().0.iter().all(|q| q[3] == 0) {
            // Older icons omit alpha and store transparency in the mask instead.
            let m = read_bitmap(mask.0)?;
            if m.w != p.w || m.h < p.h {
                return None;
            }
            for (q, m) in p.bgra.as_chunks_mut::<4>().0.iter_mut().zip(m.bgra.as_chunks::<4>().0) {
                q[3] = if m[0] == 0 { 255 } else { 0 };
            }
        }
        premultiply(&mut p.bgra);
        return Some(p);
    }
    // Monochrome icons stack AND and XOR masks in a single double-height bitmap.
    let m = read_bitmap(mask.0)?;
    let h = m.h / 2;
    if h == 0 || m.h != h * 2 {
        return None;
    }
    let half = (m.w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    let mut bgra = vec![0u8; half];
    for (i, dst) in bgra.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let off = i * 4;
        if m.bgra[off] == 0 {
            let v = m.bgra[half + off];
            dst.copy_from_slice(&[v, v, v, 255]);
        }
    }
    Some(Pixels { w: m.w, h, bgra })
}

pub fn of(path: &str, size: u32) -> Option<Pixels> {
    if path.is_empty() || size == 0 {
        return None;
    }
    // SHDefExtractIconW packs large size in the low 16 bits.
    let wanted = size.min(256);
    if Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        if let Some(p) = from_exe(path, wanted).and_then(|i| to_pixels(&i)) {
            return Some(p);
        }
    }
    from_shell(path, wanted).and_then(|i| to_pixels(&i))
}
