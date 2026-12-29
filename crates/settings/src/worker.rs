//! A thread that does everything that can take a while. It sleeps until it is told to do something, and after a change it
//! reads back what is really so.
use crate::sys::parts::{self, Failed};
use crate::sys::{machine, personal, sound};
use settings::config::{Change, FilesConfig};
use settings::facts::{Looks, Machine, Parts, Sound};
use smooth_platform::one::Kind;
use std::sync::mpsc::{channel, Receiver, Sender};
use window::win::NEWS;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub enum Order {
    /// The computer itself, which does not change.
    Machine,
    /// The programs, the settings of Tệp and the colours.
    Read,
    ShellStart,
    ShellQuit,
    ShellSettings,
    Autostart(bool),
    Instead(bool),
    ExplorerNow,
    Open(Kind),
    Default(takeover::Part, bool),
    Restore,
    Files(Change),
    Look(personal::Value, bool),
    Buttons(bool),
    ButtonsAll,
    Volume(f32),
    Mute(bool),
    /// Say so if there is no output at all.
    Sound,
    /// The shell's sound thread was asked to change the output; see whether it did.
    Device(String),
    Address(&'static str),
    Uninstall,
}

pub enum News {
    Machine(Machine),
    Parts(Box<Parts>),
    FilesConfig(Option<FilesConfig>),
    Looks(Looks),
    /// From the shell's sound thread.
    Sound(Sound),
    /// Volume and mute, read back.
    Level(f32, bool),
    Left(Vec<String>),
    Failed([&'static str; 2], String),
}

/// How news reaches the window from any thread.
#[derive(Clone)]
pub struct Tell {
    out: Sender<News>,
    window: isize,
}

impl Tell {
    pub fn tell(&self, n: News) {
        if self.out.send(n).is_ok() {
            let _ = unsafe { PostMessageW(Some(HWND(self.window as _)), NEWS, WPARAM(0), LPARAM(0)) };
        }
    }
}

pub fn start(win: HWND) -> (Sender<Order>, Tell, Receiver<News>) {
    let (orders, inbox) = channel();
    let (out, news) = channel();
    let tell = Tell { out, window: win.0 as isize };
    let mine = tell.clone();
    std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        serve(inbox, &mine);
        if com {
            CoUninitialize();
        }
    });
    (orders, tell, news)
}

fn serve(inbox: Receiver<Order>, to: &Tell) {
    let mut waiting: Option<Order> = None;
    loop {
        let Some(mut order) = waiting.take().or_else(|| inbox.recv().ok()) else { return };
        // A dragged slider sends many values; only the latest matters.
        while let Order::Volume(_) = order {
            match inbox.try_recv() {
                Ok(next @ Order::Volume(_)) => order = next,
                Ok(other) => {
                    waiting = Some(other);
                    break;
                }
                Err(_) => break,
            }
        }
        let outcome = |r: Result<(), Failed>| {
            if let Err(Failed(what, why)) = r {
                to.tell(News::Failed(what, why));
            }
        };
        let read = || {
            to.tell(News::Parts(Box::new(parts::read())));
            to.tell(News::FilesConfig(parts::files_config()));
            to.tell(News::Looks(personal::read()));
        };
        let level = |r: windows::core::Result<(f32, bool)>| match r {
            Ok((v, m)) => to.tell(News::Level(v, m)),
            Err(e) => to.tell(News::Failed(["Không đổi được âm lượng", "The volume could not be changed"], e.message())),
        };
        match order {
            Order::Machine => to.tell(News::Machine(machine::read())),
            Order::Read => read(),
            Order::ShellStart => {
                outcome(parts::start_shell());
                read();
            }
            Order::ShellQuit => {
                outcome(parts::quit_shell());
                read();
            }
            Order::ShellSettings => outcome(parts::shell_settings()),
            Order::Autostart(on) => {
                outcome(parts::set_autostart(on));
                read();
            }
            Order::Instead(on) => {
                outcome(parts::set_instead(on));
                read();
            }
            Order::ExplorerNow => outcome(parts::explorer_now()),
            Order::Open(kind) => outcome(parts::open(kind)),
            Order::Default(..) | Order::Restore => {
                let done = if let Order::Default(part, on) = order { parts::set_default(part, on) } else { parts::restore() };
                match done {
                    Ok(left) => to.tell(News::Left(left)),
                    Err(e) => outcome(Err(e)),
                }
                read();
            }
            Order::Files(change) => {
                outcome(parts::change_files(change));
                to.tell(News::FilesConfig(parts::files_config()));
            }
            Order::Look(value, on) => {
                if !personal::set(value, on) {
                    to.tell(News::Failed(["Windows không nhận thay đổi", "Windows did not take the change"], String::new()));
                }
                to.tell(News::Looks(personal::read()));
            }
            Order::Buttons(on) => {
                outcome(parts::set_buttons(on));
                read();
            }
            Order::ButtonsAll => {
                outcome(parts::buttons_everywhere());
                read();
            }
            Order::Volume(x) => level(sound::set_volume(x)),
            Order::Mute(on) => level(sound::set_mute(on)),
            Order::Sound => {
                if !sound::present() {
                    to.tell(News::Sound(Sound::default()));
                }
            }
            Order::Device(id) => {
                if !sound::became(&id) {
                    to.tell(News::Failed(["Không đổi được thiết bị phát", "The output could not be changed"], String::new()));
                }
            }
            Order::Address(a) => outcome(parts::open_address(a)),
            Order::Uninstall => outcome(parts::uninstall()),
        }
    }
}
