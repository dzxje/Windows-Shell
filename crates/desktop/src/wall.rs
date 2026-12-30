//! The wallpaper of one screen: decoded once into a file of exactly the size of the screen, which is then mapped.
use crate::picture::{lie, Fit};
use std::fs::File;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::Shell::*;

/// Left, top, width, height.
type Place = (i32, i32, i32, i32);

/// What is to be seen, on all screens.
#[derive(Clone, Debug, PartialEq)]
pub struct Paper {
    /// By screen, as Windows may show a different one on each.
    pub files: Vec<Option<PathBuf>>,
    pub fit: Fit,
    /// `0x00BBGGRR`.
    pub colour: u32,
}

/// Reads the settings of Windows for screens at these places. Takes a while, so not on the window's thread.
pub fn paper(screens: &[(i32, i32, i32, i32)]) -> Paper {
    use smooth_platform::wallpaper::{current, Picture};
    let set = || unsafe {
        let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        Ok::<_, Error>((Fit::of(d.GetPosition()?.0), d.GetBackgroundColor()?.0))
    };
    let (fit, colour) = set().unwrap_or((Fit::Fill, 0));
    let mut files = vec![];
    for (x, y, w, h) in screens {
        files.push(match current(x + w / 2, y + h / 2) {
            Picture::File(f) => Some(f.into()),
            Picture::Colour(..) => None,
        });
    }
    Paper { files, fit, colour }
}

/// A picture as large as the screen.
pub struct Wall {
    bitmap: HBITMAP,
    section: HANDLE,
    _file: File,
}
impl Wall {
    /// For painting from.
    pub fn bitmap(&self) -> HBITMAP {
        self.bitmap
    }
}
impl Drop for Wall {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.bitmap.into());
            let _ = CloseHandle(self.section);
        }
    }
}
// Made on a worker and handed to the window's thread; the handles belong to the process.
unsafe impl Send for Wall {}

/// By this it is known whether the file still shows what is wanted.
fn mark(paper: &Paper, n: usize, screen: (i32, i32, i32, i32), all: (i32, i32, i32, i32)) -> String {
    let file = paper.files.get(n).cloned().flatten();
    let about = file.as_ref().and_then(|f| f.metadata().ok()).map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis())));
    format!("1 {file:?} {about:?} {:?} {:06x} {screen:?} {all:?}", paper.fit, paper.colour)
}

/// Makes or finds the picture for screen `n`. `None` where only the colour is to be seen.
pub fn load(dir: &Path, paper: &Paper, n: usize, screen: Place, all: Place) -> Option<Wall> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let file = paper.files.get(n)?.as_ref()?;
    let (w, h) = (screen.2, screen.3);
    if w <= 0 || h <= 0 {
        return None;
    }
    // One that is shown is never written to: what differs in anything has another name, and is there only when it is whole.
    let mut hash = DefaultHasher::new();
    mark(paper, n, screen, all).hash(&mut hash);
    let name = format!("wall-{n}-{:016x}", hash.finish());
    let data = dir.join(format!("{name}.raw"));
    let size = w as u64 * h as u64 * 4;
    if data.metadata().is_ok_and(|m| m.len() == size) {
        if let Some(wall) = open(&data, w, h).map(|o| o.0) {
            return Some(wall);
        }
    }
    let _ = std::fs::create_dir_all(dir);
    let part = dir.join(format!("{name}.{}.part", std::process::id()));
    let made = (|| {
        let (wall, bits) = open(&part, w, h)?;
        let out = unsafe { std::slice::from_raw_parts_mut(bits as *mut u8, size as usize) };
        fill(out, paper.colour);
        unsafe {
            decode(file, paper.fit, screen, all, out).ok()?;
            let _ = GdiFlush();
            // Written to the disk, so that Windows may take the pages away.
            let _ = FlushViewOfFile(bits, 0);
        }
        drop(wall);
        std::fs::rename(&part, &data).ok()
    })();
    if made.is_none() {
        let _ = std::fs::remove_file(&part);
        return None;
    }
    // Those from before. One that is still shown goes with the next change.
    for old in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let other = old.file_name().to_string_lossy().into_owned();
        if other.starts_with(&format!("wall-{n}-")) && !other.starts_with(&name) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    open(&data, w, h).map(|o| o.0)
}

/// Maps a file as a picture of that size, and says where its pixels are.
fn open(data: &Path, w: i32, h: i32) -> Option<(Wall, *mut std::ffi::c_void)> {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_ALL: u32 = 7;
    unsafe {
        let f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(SHARE_ALL).open(data).ok()?;
        f.set_len(w as u64 * h as u64 * 4).ok()?;
        let section = CreateFileMappingW(HANDLE(f.as_raw_handle()), None, PAGE_READWRITE, 0, 0, None).ok()?;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        match CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, Some(section), 0) {
            Ok(bitmap) => Some((Wall { bitmap, section, _file: f }, bits)),
            Err(_) => {
                let _ = CloseHandle(section);
                None
            }
        }
    }
}

fn fill(out: &mut [u8], colour: u32) {
    let c = [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8, 255];
    out.as_chunks_mut::<4>().0.iter_mut().for_each(|p| *p = c);
}

/// Scales the picture and copies what is seen of it, without ever holding all of it in memory.
unsafe fn decode(file: &Path, fit: Fit, screen: (i32, i32, i32, i32), all: (i32, i32, i32, i32), out: &mut [u8]) -> Result<()> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let frame = f.CreateDecoderFromFilename(&HSTRING::from(file.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut pw, mut ph) = (0, 0);
        frame.GetSize(&mut pw, &mut ph)?;
        let l = lie(fit, (pw, ph), screen, all);
        let scaled: IWICBitmapSource = if (l.w, l.h) == (pw, ph) {
            frame.cast()?
        } else {
            let s = f.CreateBitmapScaler()?;
            s.Initialize(&frame, l.w, l.h, WICBitmapInterpolationModeFant)?;
            s.cast()?
        };
        let c = f.CreateFormatConverter()?;
        c.Initialize(&scaled, &GUID_WICPixelFormat32bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (sw, sh) = (screen.2, screen.3);
        let mut put = |x: i32, y: i32| -> Result<()> {
            let (left, top) = (x.max(0), y.max(0));
            let (right, bottom) = ((x + l.w as i32).min(sw), (y + l.h as i32).min(sh));
            if right <= left || bottom <= top {
                return Ok(());
            }
            let part = WICRect { X: left - x, Y: top - y, Width: right - left, Height: bottom - top };
            let at = (top * sw + left) as usize * 4;
            c.CopyPixels(&part, sw as u32 * 4, &mut out[at..])
        };
        if fit == Fit::Tile {
            for y in (0..sh).step_by(l.h.max(1) as usize) {
                for x in (0..sw).step_by(l.w.max(1) as usize) {
                    put(x, y)?;
                }
            }
            Ok(())
        } else {
            put(l.x, l.y)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A new wallpaper while the old one is shown: the old one is not written to, and both have the right pixels.
    #[test]
    fn one_that_is_shown_stays_as_it_is() {
        let dir = std::env::temp_dir().join(format!("desktop-wall-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // The smallest pictures there are: one red pixel, one blue one.
        let bmp = |name: &str, bgr: [u8; 3]| {
            let mut b = vec![b'B', b'M', 58, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 24, 0];
            b.resize(54, 0);
            b.extend(bgr);
            b.push(0);
            std::fs::write(dir.join(name), b).unwrap();
            Paper { files: vec![Some(dir.join(name))], fit: Fit::Stretch, colour: 0 }
        };
        let (red, blue) = (bmp("r.bmp", [0, 0, 255]), bmp("b.bmp", [255, 0, 0]));
        let d = dir.clone();
        std::thread::spawn(move || unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
            let s = (0, 0, 40, 30);
            let pixel = |w: &Wall| {
                let dc = CreateCompatibleDC(None);
                let old = SelectObject(dc, w.bitmap().into());
                let c = GetPixel(dc, 20, 15).0;
                SelectObject(dc, old);
                let _ = DeleteDC(dc);
                c
            };
            let one = load(&d, &red, 0, s, s).unwrap();
            let two = load(&d, &blue, 0, s, s).unwrap();
            assert_eq!((pixel(&one), pixel(&two)), (0x0000ff, 0xff0000));
            // From the file this time.
            assert_eq!(pixel(&load(&d, &blue, 0, s, s).unwrap()), 0xff0000);
        })
        .join()
        .unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
