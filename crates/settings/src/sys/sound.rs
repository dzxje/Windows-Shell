//! The volume of the output in use. The list of outputs and the choosing of one are the shell's (`smooth_platform::audio`).
use smooth_platform::util;
use std::time::Duration;
use windows::core::Result;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

fn output() -> Result<IMMDevice> {
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(eRender, eMultimedia)
    }
}

pub fn present() -> bool {
    output().is_ok()
}

/// Volume and mute as they are now.
fn state(v: &IAudioEndpointVolume) -> Result<(f32, bool)> {
    unsafe { Ok((v.GetMasterVolumeLevelScalar()?, v.GetMute()?.as_bool())) }
}

fn with(change: impl FnOnce(&IAudioEndpointVolume) -> Result<()>) -> Result<(f32, bool)> {
    let v: IAudioEndpointVolume = unsafe { output()?.Activate(CLSCTX_ALL, None)? };
    change(&v)?;
    state(&v)
}

/// Sets the volume, and like the volume keys takes the mute off unless it goes to nothing.
pub fn set_volume(x: f32) -> Result<(f32, bool)> {
    with(|v| unsafe {
        v.SetMasterVolumeLevelScalar(x.clamp(0.0, 1.0), std::ptr::null())?;
        v.SetMute(x <= 0.001, std::ptr::null())
    })
}

pub fn set_mute(on: bool) -> Result<(f32, bool)> {
    with(|v| unsafe { v.SetMute(on, std::ptr::null()) })
}

/// Whether the output in use becomes this one before long.
pub fn became(id: &str) -> bool {
    for _ in 0..15 {
        let now = output().and_then(|d| unsafe { d.GetId() }).map(util::take);
        if now.is_ok_and(|n| n == id) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}
