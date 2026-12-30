//! A thread that asks Windows, so that the window never waits. It sleeps until it is told to do something.
use crate::sys::{act, gpu, icon, perf::Perf, procs::Sampler, service, startup, users};
use std::sync::mpsc::{channel, Receiver, Sender};
use tasks_core::model::*;
use window::win::NEWS;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Edge of an icon in pixels: sharp at 200 % where it is shown largest.
const ICON: u32 = 48;

/// What the page that is open shows, so that nothing else is asked for. The numbers of the whole computer always are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Want {
    pub procs: bool,
    /// Whose they are and how they were started.
    pub details: bool,
    pub gpu: bool,
    pub sessions: bool,
    pub services: bool,
}

pub enum Order {
    Sample(Want),
    /// What a service says about itself.
    About(String),
    Control(String, u32, Verb),
    Priority(Id, Priority),
    Run(String, bool),
    Icon(String),
    Startup,
    Switch(Startup, bool),
    End(Vec<Id>),
    Efficiency(Id, bool),
    Reveal(String),
}

pub enum News {
    /// Processes and sessions only if they were wanted.
    Sample(Option<Vec<Proc>>, Box<Reading>, Option<Vec<Session>>),
    Services(Vec<Service>),
    About(String, Option<String>),
    Icon(String, Option<icon::Pixels>),
    Startup(Vec<Startup>),
    /// What was asked for did not work.
    Failed(Fail),
    /// It did, and the numbers are out of date.
    Changed,
}

/// Brings news to the window, from any thread.
#[derive(Clone)]
struct Teller {
    out: Sender<News>,
    win: isize,
}

impl Teller {
    fn tell(&self, n: News) {
        if self.out.send(n).is_ok() {
            let _ = unsafe { PostMessageW(Some(HWND(self.win as _)), NEWS, WPARAM(0), LPARAM(0)) };
        }
    }
    /// For what may take long, such as a question of Windows or a service that does not want to stop.
    fn aside(&self, work: impl FnOnce(&Teller) + Send + 'static) {
        let me = self.clone();
        std::thread::spawn(move || with_com(|| work(&me)));
    }
}

fn with_com(work: impl FnOnce()) {
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        work();
        if com {
            CoUninitialize();
        }
    }
}

pub fn start(win: HWND) -> (Sender<Order>, Receiver<News>) {
    let (orders, inbox) = channel();
    let (out, news) = channel();
    let teller = Teller { out, win: win.0 as isize };
    std::thread::spawn(move || with_com(|| serve(inbox, &teller)));
    (orders, news)
}

fn serve(inbox: Receiver<Order>, teller: &Teller) {
    let (mut procs, mut perf, mut cards) = (Sampler::new(), Perf::new(), gpu::Sampler::default());
    let tell = |n| teller.tell(n);
    let outcome = |r: Result<(), Fail>| tell(r.map_or_else(News::Failed, |_| News::Changed));
    for order in inbox {
        match order {
            Order::Sample(want) => {
                let mut reading = perf.sample();
                let mut busy = gpu::Procs::default();
                if want.gpu {
                    (reading.gpus, busy) = cards.sample();
                } else {
                    cards.rest();
                }
                let all = want.procs.then(|| {
                    let mut all = procs.sample(want.details);
                    for p in &mut all {
                        (p.gpu, p.gpu_memory) = busy.get(&p.id.pid).copied().unwrap_or_default();
                    }
                    all
                });
                tell(News::Sample(all, Box::new(reading), want.sessions.then(users::list)));
                if want.services {
                    tell(News::Services(service::list()));
                }
            }
            Order::About(name) => {
                let text = service::about(&name);
                tell(News::About(name, text));
            }
            Order::Control(name, pid, verb) => teller.aside(move |t| {
                let r = service::control(&name, pid, verb);
                t.tell(r.map_or_else(News::Failed, |_| News::Changed));
            }),
            Order::Priority(id, to) => outcome(act::priority(id, to)),
            Order::Run(text, admin) => teller.aside(move |t| match act::run(&text, admin) {
                Ok(_) => t.tell(News::Changed),
                Err(e) => t.tell(News::Failed(e)),
            }),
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
