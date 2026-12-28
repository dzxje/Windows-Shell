//! Light or dark, and transparency: the values the Settings of Windows writes, and telling everyone.
use settings::facts::Looks;
use smooth_platform::util;
use windows::core::w;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};

const PERSONAL: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

#[derive(Clone, Copy)]
pub enum Value {
    AppsDark,
    SystemDark,
    Transparency,
}

impl Value {
    fn name(self) -> &'static str {
        match self {
            Value::AppsDark => "AppsUseLightTheme",
            Value::SystemDark => "SystemUsesLightTheme",
            Value::Transparency => "EnableTransparency",
        }
    }
    /// The dark ones are kept the other way round: as "use light".
    fn number(self, on: bool) -> u32 {
        match self {
            Value::AppsDark | Value::SystemDark => u32::from(!on),
            Value::Transparency => u32::from(on),
        }
    }
}

/// What is not written is Windows' default: light, and transparent.
pub fn read() -> Looks {
    let is = |v: Value, default: u32| util::reg_u32(HKEY_CURRENT_USER, PERSONAL, v.name()).unwrap_or(default);
    Looks { apps_dark: is(Value::AppsDark, 1) == 0, system_dark: is(Value::SystemDark, 1) == 0, transparency: is(Value::Transparency, 1) != 0 }
}

/// Writes, tells every window, and says whether it is so now.
pub fn set(value: Value, on: bool) -> bool {
    if util::reg_set_u32(HKEY_CURRENT_USER, PERSONAL, value.name(), value.number(on)).is_err() {
        return false;
    }
    // A hung window is not waited for.
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").0 as isize), SMTO_ABORTIFHUNG, 200, None);
    }
    util::reg_u32(HKEY_CURRENT_USER, PERSONAL, value.name()) == Some(value.number(on))
}
