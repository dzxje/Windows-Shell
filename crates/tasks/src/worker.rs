//! A thread that asks Windows, so that the window never waits. It sleeps until it is told to do something.
use crate::sys::{act, icon, perf::Perf, procs::Sampler, startup};
use std::sync::mpsc::{channel, Receiver, Sender};
use tasks_core::model::*;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Something is waiting in the receiver.
pub const NEWS: u32 = WM_APP + 1;
/// Edge of an icon in pixels: sharp at 200 % where it is shown largest.
const ICON: u32 = 48;

pub enum Order {
    Sample,
    Icon(String),
    Startup,
    Switch(Startup, bool),
    End(Vec<Id>),
    Efficiency(Id, bool),
    Reveal(String),
}

pub enum News {
    Sample(Vec<Proc>, Box<Reading>),
    Icon(String, Option<icon::Pixels>),
    Startup(Vec<Startup>),
    /// What was asked for did not work.
    Failed(Fail),
    /// It did, and the numbers are out of date.
    Changed,
}

pub fn start(win: HWND) -> (Sender<Order>, Receiver<News>) {
    let (orders, inbox) = channel();
    let (out, news) = channel();
    let win = win.0 as isize;
    std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        serve(inbox, &|n| {
            if out.send(n).is_ok() {
                let _ = PostMessageW(Some(HWND(win as _)), NEWS, WPARAM(0), LPARAM(0));
            }
        });
        if com {
            CoUninitialize();
        }
    });
    (orders, news)
}

fn serve(inbox: Receiver<Order>, tell: &dyn Fn(News)) {
    let (mut procs, mut perf) = (Sampler::new(), Perf::new());
    let outcome = |r: Result<(), Fail>| tell(r.map_or_else(News::Failed, |_| News::Changed));
    for order in inbox {
        match order {
            Order::Sample => tell(News::Sample(procs.sample(), Box::new(perf.sample()))),
            Order::Icon(path) => {
                let i = icon::of(&path, ICON);
                tell(News::Icon(path, i));
            }
            Order::Startup => tell(News::Startup(startup::list())),
            Order::Switch(item, on) => {
                if let Err(e) = startup::set(&item, on) {
                    tell(News::Failed(e));
                }
                tell(News::Startup(startup::list()));
            }
            // The first refusal is told, the others are tried all the same. Gone is what was wanted.
            Order::End(ids) => {
                let refused: Vec<Fail> = ids.into_iter().filter_map(|id| act::end(id).err()).filter(|f| *f != Fail::Gone).collect();
                outcome(refused.first().map_or(Ok(()), |f| Err(*f)));
            }
            Order::Efficiency(id, on) => outcome(act::efficiency(id, on)),
            Order::Reveal(path) => {
                if let Err(e) = act::reveal(&path) {
                    tell(News::Failed(e));
                }
            }
        }
    }
}
