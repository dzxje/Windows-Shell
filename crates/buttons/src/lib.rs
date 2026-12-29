//! What needs no Windows: where the buttons are, how they are painted, and which programs are left alone.
use std::collections::BTreeSet;
#[cfg(windows)]
pub mod over;

/// The class of the window that `--quit` and the settings look for.
pub const HOST: &str = "WindowsShellButtonsHost";
/// The classes of our own windows, which have round buttons already.
pub const OURS: [&str; 3] = ["SmoothFiles", "WindowsShellTasks", "WindowsShellSettings"];
/// The entry that started them with Windows when they were a program of their own.
pub const RUN_NAME: &str = "Windows Shell Buttons";
/// The list of programs that keep their own, below `%LOCALAPPDATA%\WindowsShell`.
pub const SKIP_FILE: &str = "buttons-skip.txt";

/// Whether they are switched on: `1` or `0`, in the same folder.
pub const STATE_FILE: &str = "buttons.txt";

/// Whether they are to be there. Before that file there was only the entry that started them.
#[cfg(windows)]
pub fn wanted() -> bool {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    match state_file().and_then(|f| std::fs::read_to_string(f).ok()) {
        Some(t) => t.trim() == "1",
        None => smooth_platform::util::reg_text(HKEY_CURRENT_USER, smooth_platform::one::RUN_KEY, RUN_NAME).is_some(),
    }
}
#[cfg(windows)]
pub fn want(on: bool) -> std::io::Result<()> {
    let file = state_file().ok_or_else(|| std::io::Error::other("LOCALAPPDATA is not set"))?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, if on { "1" } else { "0" })
}
#[cfg(windows)]
fn state_file() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?).join("WindowsShell").join(STATE_FILE))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Minimise,
    Zoom,
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// The window has the keyboard. Behind, the buttons are grey until the pointer comes.
    pub front: bool,
    /// The pointer is over them: they show their symbols.
    pub over: bool,
    pub down: Option<Kind>,
    pub maximised: bool,
    pub minimise: bool,
    pub zoom: bool,
}

const RADIUS: f32 = 6.5;
/// From the right edge to the middle of the last one, and from one middle to the next.
const LAST: f32 = 22.0;
const STEP: f32 = 21.0;

impl Look {
    /// From left to right. Closing stays in the corner, where the hand looks for it.
    pub fn kinds(&self) -> impl DoubleEndedIterator<Item = Kind> {
        [(self.minimise, Kind::Minimise), (self.zoom, Kind::Zoom), (true, Kind::Close)].into_iter().filter(|k| k.0).map(|k| k.1)
    }
    fn middles(&self, w: f32, s: f32) -> impl Iterator<Item = (Kind, f32)> {
        self.kinds().rev().enumerate().map(move |(i, k)| (k, w - (LAST + STEP * i as f32) * s))
    }
    /// The button at a point. The areas touch, and reach from top to bottom as those of Windows do; the last one goes to the corner.
    pub fn at(&self, x: i32, w: i32, s: f32) -> Option<Kind> {
        let x = x as f32 + 0.5;
        self.middles(w as f32, s).find(|(k, cx)| x >= cx - STEP / 2.0 * s && (*k == Kind::Close || x < cx + STEP / 2.0 * s)).map(|k| k.0)
    }
}

/// Is a point, in units from the middle of a button, part of its symbol?
fn ink(k: Kind, x: f32, y: f32, maximised: bool) -> bool {
    match k {
        Kind::Close => (x.abs() - y.abs()).abs() < 0.95 && x.abs() < 3.1,
        Kind::Minimise => y.abs() < 0.75 && x.abs() < 3.6,
        Kind::Zoom => {
            // Two triangles pointing outwards, and at each other when maximised.
            let (x, y) = if x + y > 0.0 { (-x, -y) } else { (x, y) };
            if maximised {
                x < -0.4 && y < -0.4 && x + y > -5.0
            } else {
                x > -3.4 && y > -3.4 && x + y < -1.5
            }
        }
    }
}

fn mix(under: u32, over: u32, a: f32) -> u32 {
    (0..3).fold(0, |out, i| {
        let c = |v: u32| (v >> (8 * i) & 0xff) as f32;
        out | ((c(under) + (c(over) - c(under)) * a).round() as u32) << (8 * i)
    })
}

/// The patch with the buttons, `0xAARRGGBB` with the colours multiplied. `column` is what the title bar looks like beside them,
/// from top to bottom, and goes on under them. `corner` is the radius of the window's corner, 0 if it has none.
pub fn paint(w: usize, column: &[u32], s: f32, corner: f32, look: &Look) -> Vec<u32> {
    const N: usize = 4;
    let h = column.len();
    let cy = h as f32 / 2.0;
    let middles: Vec<_> = look.middles(w as f32, s).collect();
    let mut out = Vec::with_capacity(w * h);
    for (y, &under) in column.iter().enumerate() {
        let under = under & 0xffffff;
        // Grey that can be seen on what is there.
        let bright = (0..3).map(|i| under >> (8 * i) & 0xff).sum::<u32>() / 3;
        let grey = mix(under, if bright < 128 { 0xffffff } else { 0 }, 0.24);
        for x in 0..w {
            let near = middles.iter().find(|(_, cx)| (x as f32 + 0.5 - cx).abs() < (RADIUS + 1.0) * s && (y as f32 + 0.5 - cy).abs() < (RADIUS + 1.0) * s);
            let (mut disc, mut sign, mut there) = (0, 0, 0);
            let edge = corner > 0.0 && (x as f32) > w as f32 - corner && (y as f32) < corner;
            for i in 0..N * N {
                let (px, py) = (x as f32 + (i % N) as f32 / N as f32 + 0.125, y as f32 + (i / N) as f32 / N as f32 + 0.125);
                if let Some((k, cx)) = near {
                    let (dx, dy) = ((px - cx) / s, (py - cy) / s);
                    if dx * dx + dy * dy < RADIUS * RADIUS {
                        disc += 1;
                        sign += usize::from(look.over && ink(*k, dx, dy, look.maximised));
                    }
                }
                let (ox, oy) = (px - (w as f32 - corner), corner - py);
                there += usize::from(!edge || ox <= 0.0 || oy <= 0.0 || ox * ox + oy * oy <= corner * corner);
            }
            let part = |n: usize| n as f32 / (N * N) as f32;
            let mut c = under;
            if let Some((k, _)) = near {
                let (mut fill, mark) = match k {
                    Kind::Close => (0xff5f57, 0x6e0a04),
                    Kind::Minimise => (0xfebc2e, 0x7a4a00),
                    Kind::Zoom => (0x28c840, 0x065208),
                };
                if !look.front && !look.over {
                    fill = grey;
                }
                if look.down == Some(*k) {
                    fill = mix(fill, 0, 0.2);
                }
                c = mix(mix(c, fill, part(disc)), mark, part(sign));
            }
            out.push(((part(there) * 255.0).round() as u32) << 24 | mix(0, c, part(there)));
        }
    }
    out
}

/// Names of programs, one in a line, in lower case.
pub fn skips(text: &str) -> BTreeSet<String> {
    text.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()
}

/// The name of the program in a path, in lower case.
pub fn name_of(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or(path).to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: Look = Look { front: true, over: false, down: None, maximised: false, minimise: true, zoom: true };
    #[test]
    fn closing_is_in_the_corner() {
        assert_eq!(ALL.kinds().collect::<Vec<_>>(), [Kind::Minimise, Kind::Zoom, Kind::Close]);
        for s in [1.0, 1.25, 2.0] {
            let w = (138.0 * s) as i32;
            assert_eq!(ALL.at(w - 1, w, s), Some(Kind::Close));
            assert_eq!(ALL.at(w - (43.0 * s) as i32, w, s), Some(Kind::Zoom));
            assert_eq!(ALL.at(w - (64.0 * s) as i32, w, s), Some(Kind::Minimise));
            assert_eq!(ALL.at(2, w, s), None);
        }
        let dialog = Look { minimise: false, zoom: false, ..ALL };
        assert_eq!(dialog.at(30, 46, 1.0), Some(Kind::Close));
        assert_eq!(dialog.kinds().count(), 1);
    }
    #[test]
    fn the_title_bar_goes_on_under_the_buttons() {
        let column: Vec<u32> = (0..32).map(|y| 0x202020 + y * 0x010101).collect();
        let at = |p: &[u32], x: usize, y: usize| p[y * 138 + x];
        let p = paint(138, &column, 1.0, 8.0, &ALL);
        assert_eq!(p.len(), 138 * 32);
        for (y, c) in column.iter().enumerate() {
            assert_eq!(at(&p, 0, y), 0xff000000 | c);
        }
        // The corner of the window stays free, the rest is closed.
        assert_eq!(at(&p, 137, 0), 0);
        assert_eq!(at(&p, 137, 20) >> 24, 0xff);
        assert_eq!(at(&p, 116, 16), 0xffff5f57);
        assert_eq!(at(&paint(138, &column, 1.0, 0.0, &ALL), 137, 0) >> 24, 0xff);
        // Behind, and with the pointer over them.
        assert_ne!(at(&paint(138, &column, 1.0, 8.0, &Look { front: false, ..ALL }), 116, 16), 0xffff5f57);
        assert_ne!(at(&paint(138, &column, 1.0, 8.0, &Look { over: true, ..ALL }), 116, 16), 0xffff5f57);
    }
    #[test]
    fn the_programs_left_alone() {
        let s = skips("# mine\r\nZalo.exe\r\n\r\n  chrome.exe \n");
        assert_eq!(s.into_iter().collect::<Vec<_>>(), ["chrome.exe", "zalo.exe"]);
        assert_eq!(name_of(r"C:\A b\Zalo.EXE"), "zalo.exe");
    }
}
