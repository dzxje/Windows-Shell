//! What a thread with a window needs from Windows for as long as it runs.
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::System::DispatcherQueueController;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// `AsyncStatus::Started`, which `windows` does not pass on.
const STARTED: i32 = 0;

/// An apartment, also for dragging and the clipboard, and the queue the compositor works with. Keep it first and drop it last.
pub struct Thread(Option<DispatcherQueueController>);

impl Thread {
    pub fn new() -> Result<Thread> {
        unsafe { OleInitialize(None)? };
        // From here on the apartment is left again whatever happens.
        let mut t = Thread(None);
        let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_NONE };
        t.0 = Some(unsafe { CreateDispatcherQueueController(options)? });
        Ok(t)
    }
}

impl Drop for Thread {
    /// A queue that is not shut down keeps its thread's compositor, and what that holds, until the process ends.
    fn drop(&mut self) {
        if let Some(over) = self.0.take().and_then(|q| q.ShutdownQueueAsync().ok()) {
            let end = Instant::now() + Duration::from_secs(2);
            while over.Status().is_ok_and(|s| s.0 == STARTED) && Instant::now() < end {
                unsafe {
                    MsgWaitForMultipleObjects(None, false, 20, QS_ALLINPUT);
                    let mut m = MSG::default();
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&m);
                    }
                }
            }
        }
        unsafe { OleUninitialize() };
    }
}
