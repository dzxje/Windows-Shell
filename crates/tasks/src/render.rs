//! Draws a page into a file without a window: `tasks --render processes out.png light en scale=2`.
use crate::demo;
use crate::state::{Ask, Page};
use crate::ui::Ui;
use crate::views::frame;
use smooth_compose::Gfx;
use tasks_core::text::Lang;
use windows::core::{Error, Result, HSTRING};
use windows::Win32::Foundation::{E_INVALIDARG, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::WinRT::*;

/// `page out.png [light] [vi|en] [scale=2] [size=980x680]`; the page can also be `question`.
pub fn run(args: &[String]) -> Result<()> {
    let wrong = || Error::new(E_INVALIDARG, "--render processes|performance|startup|question out.png [light] [vi|en] [scale=2] [size=980x680]");
    let (Some(name), Some(file)) = (args.first(), args.get(1)) else { return Err(wrong()) };
    let has = |f: &str| args.iter().any(|a| a == f);
    let val = |f: &str| args.iter().find_map(|a| a.strip_prefix(f)?.strip_prefix('='));
    let scale = val("scale").and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0).clamp(0.5, 4.0);
    let (w, h) = val("size").and_then(|s| s.split_once('x')).and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))).unwrap_or((980.0, 680.0));
    let (w, h) = (w.clamp(200.0, 4000.0), h.clamp(200.0, 4000.0));
    let page = page(if name == "question" { "processes" } else { name }).ok_or_else(wrong)?;
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        let mut st = demo::state(!has("light"), if has("en") { Lang::En } else { Lang::Vi }, page);
        if name == "question" {
            st.ask = st.rows.iter().find(|r| r.critical && !r.title.is_empty()).map(|r| Ask { title: r.title.clone(), ids: r.ids.clone(), critical: true, system: true });
        }
        let gfx = Gfx::new()?;
        // The first call only starts the collection.
        gfx.shared.cut();
        let px = ((w * scale) as u32, (h * scale) as u32);
        let bgra = gfx.offscreen(px.0, px.1, scale, |p| frame::draw(&mut Ui::new(p, &st)))?;
        for s in gfx.shared.cut() {
            println!("cut: {s}");
        }
        save(file, px.0, px.1, &bgra)
    }
}

pub fn page(name: &str) -> Option<Page> {
    Some(match name {
        "processes" => Page::Processes,
        "performance" => Page::Performance,
        "startup" => Page::Startup,
        _ => return None,
    })
}

/// The page covers everything, so the pixels are opaque.
unsafe fn save(file: &str, w: u32, h: u32, bgra: &[u8]) -> Result<()> {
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
