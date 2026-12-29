//! Draws a picture of a program into a file without a window: `program --render <view> out.png light en scale=2`.
use crate::canvas;
use smooth_compose::{Gfx, Painter};
use windows::core::{Error, Result, HSTRING};
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

/// `[light] [vi|en] [scale=2] [size=980x680]`
pub struct Shot {
    pub light: bool,
    pub english: bool,
    pub scale: f32,
    pub size: (f32, f32),
}

impl Shot {
    pub fn parse(args: &[String]) -> Shot {
        let has = |f: &str| args.iter().any(|a| a == f);
        let val = |f: &str| args.iter().find_map(|a| a.strip_prefix(f)?.strip_prefix('='));
        let scale = val("scale").and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0).clamp(0.5, 4.0);
        let (w, h) = val("size").and_then(|s| s.split_once('x')).and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))).unwrap_or((980.0, 680.0));
        Shot { light: has("light"), english: has("en"), scale, size: (w.clamp(200.0, 4000.0), h.clamp(200.0, 4000.0)) }
    }

    /// Paints once into memory and writes a PNG.
    pub fn save(&self, file: &str, draw: impl FnOnce(&mut Painter)) -> Result<()> {
        let _queue = canvas::start_thread()?;
        let gfx = Gfx::new()?;
        // The first call only starts the collection.
        gfx.shared.cut();
        let px = ((self.size.0 * self.scale) as u32, (self.size.1 * self.scale) as u32);
        let bgra = gfx.offscreen(px.0, px.1, self.scale, draw)?;
        for s in gfx.shared.cut() {
            println!("cut: {s}");
        }
        unsafe { png(file, px.0, px.1, &bgra) }
    }
}

/// The page covers everything, so the pixels are opaque.
unsafe fn png(file: &str, w: u32, h: u32, bgra: &[u8]) -> Result<()> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = f.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        e.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(Error::empty)?;
        frame.Initialize(None)?;
        frame.SetSize(w, h)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(h, w * 4, bgra)?;
        frame.Commit()?;
        e.Commit()
    }
}
