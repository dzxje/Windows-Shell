//! Colours the way Windows is set: dark or light, accent, high contrast.
use smooth_shapes::color::{Color, Palette};
use windows::core::w;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub pal: Palette,
    /// High contrast: outlines instead of shades, and nothing shines through.
    pub contrast: bool,
    pub clear: bool,
}

/// What Windows comes with, 0078D4.
const BLUE: Color = Color { r: 0.0, g: 120.0 / 255.0, b: 212.0 / 255.0, a: 1.0 };

impl Default for Look {
    fn default() -> Self {
        Self::plain(true)
    }
}

impl Look {
    /// The same on every computer, for pictures.
    pub fn plain(dark: bool) -> Look {
        Look { pal: Palette::window(dark, BLUE), contrast: false, clear: false }
    }
    pub fn of_windows() -> Look {
        unsafe {
            let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
            let known = SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, Some(&mut hc as *mut _ as _), Default::default()).is_ok();
            if known && hc.dwFlags.contains(HCF_HIGHCONTRASTON) {
                return Look { pal: high(), contrast: true, clear: false };
            }
            let personal = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
            let dark = number(personal, w!("AppsUseLightTheme")) == Some(0);
            // Stored as 0xAABBGGRR.
            let accent = number(w!(r"Software\Microsoft\Windows\DWM"), w!("AccentColor")).map_or(BLUE, |v| of_ref(v & 0xffffff));
            Look { pal: Palette::window(dark, accent), contrast: false, clear: false }
        }
    }
}

fn of_ref(v: u32) -> Color {
    let part = |n: u32| ((v >> n) & 255) as f32 / 255.0;
    Color { r: part(0), g: part(8), b: part(16), a: 1.0 }
}

fn number(key: windows::core::PCWSTR, name: windows::core::PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)).is_ok().then_some(v) }
}

fn high() -> Palette {
    let sys = |i: SYS_COLOR_INDEX| of_ref(unsafe { GetSysColor(i) });
    let (back, text, chosen, on, off) = (sys(COLOR_WINDOW), sys(COLOR_WINDOWTEXT), sys(COLOR_HIGHLIGHT), sys(COLOR_HIGHLIGHTTEXT), sys(COLOR_GRAYTEXT));
    Palette {
        dark: back.luminance() < 0.5,
        text,
        dim: text,
        faint: off,
        card: back,
        panel: back,
        track: back.mix(text, 0.25),
        well: back,
        raised: back.mix(text, 0.25),
        glow: back.mix(text, 0.2),
        line: text,
        accent: chosen,
        on_accent: on,
        tint: (back, back),
        solid: back,
        rim: text,
        good: text,
        warn: text,
        bad: text,
    }
}
