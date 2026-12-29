//! The glyphs of the system's icon font, and the little pictures for files.
use super::Ui;
use files_core::kind::Kind;
use smooth_shapes::color::{rgb, Color};
use smooth_shapes::{rect, Rect};

pub const BACK: char = '\u{E72B}';
pub const FORWARD: char = '\u{E72A}';
pub const UP: char = '\u{E74A}';
pub const CHEVRON: char = '\u{E76C}';
pub const SEARCH: char = '\u{E721}';
pub const LIST: char = '\u{E8FD}';
pub const GRID: char = '\u{F0E2}';
pub const SORT: char = '\u{E8CB}';
pub const PANE: char = '\u{E89F}';
pub const ADD: char = '\u{E710}';
pub const CLOSE: char = '\u{E8BB}';
pub const DESKTOP: char = '\u{E7F4}';
pub const DOWNLOAD: char = '\u{E896}';
pub const DOCUMENT: char = '\u{E8A5}';
pub const PICTURE: char = '\u{EB9F}';
pub const MUSIC: char = '\u{E8D6}';
pub const VIDEO: char = '\u{E714}';
pub const DRIVE: char = '\u{EDA2}';
pub const BIN: char = '\u{E74D}';
pub const CLOUD: char = '\u{E753}';
pub const OPEN: char = '\u{E8A7}';
pub const NEW_TAB: char = '\u{E8A9}';
pub const OPEN_WITH: char = '\u{E7AC}';
pub const COPY: char = '\u{E8C8}';
pub const CUT: char = '\u{E8C6}';
pub const PASTE: char = '\u{E77F}';
pub const RENAME: char = '\u{E8AC}';
pub const MOVE: char = '\u{E8DE}';
pub const ZIP: char = '\u{F012}';
pub const INFO: char = '\u{E946}';
pub const PAUSE: char = '\u{E769}';
pub const PLAY: char = '\u{E768}';
pub const CANCEL: char = '\u{E711}';
pub const TERMINAL: char = '\u{E756}';
pub const LINK: char = '\u{E71B}';
pub const NEW_FOLDER: char = '\u{E8F4}';
pub const SELECT_ALL: char = '\u{E8B3}';
pub const HIDDEN: char = '\u{E7B3}';
pub const REFRESH: char = '\u{E72C}';
pub const MORE: char = '\u{E712}';
pub const WARNING: char = '\u{E7BA}';

/// The colour of the pages of a kind.
fn colour(kind: Kind) -> Color {
    rgb(match kind {
        Kind::Pdf => 0xff5a52,
        Kind::Image => 0x12b5a0,
        Kind::Video => 0x9b6bff,
        Kind::Audio => 0xff5fa2,
        Kind::Sheet => 0x22b25a,
        Kind::Word => 0x3f86ff,
        Kind::Slides => 0xff8a3d,
        Kind::Archive => 0xb5774a,
        Kind::App => 0x4b9dff,
        Kind::Code => 0x6f83a6,
        _ => 0x949bad,
    })
}

/// A folder or a page in the colour of its kind, filling a square. White on the page says which kind it is: a sign where it is
/// small, a word where there is room to read one.
pub fn file(ui: &Ui, kind: Kind, r: Rect, dim: f32) {
    let k = r.h / 48.0;
    let at = |x: f32, y: f32, w: f32, h: f32| rect(r.x + x * k, r.y + y * k, w * k, h * k);
    let fade = |c: Color| c.alpha(c.a * dim);
    if kind == Kind::Folder {
        // Yellow stays clear of the blue of a chosen row, and is what a folder has always been in Windows.
        let (light, deep) = (rgb(0xffd666), rgb(0xf5a623));
        ui.p.fill(at(4.0, 7.0, 19.0, 20.0), 5.0 * k, fade(deep));
        // Its left corner is hidden behind the tab.
        ui.p.fill(at(12.0, 11.0, 32.0, 18.0), 5.0 * k, fade(deep));
        ui.p.fill_gradient(at(4.0, 15.0, 40.0, 26.0), 5.0 * k, &[(0.0, fade(light)), (1.0, fade(deep))], false);
        return;
    }
    let col = colour(kind);
    let page = at(8.0, 4.0, 32.0, 40.0);
    ui.p.fill_gradient(page, 7.0 * k, &[(0.0, fade(col.mix(Color::WHITE, 0.12))), (1.0, fade(col.mix(Color::BLACK, 0.08)))], false);
    let ink = fade(Color::WHITE);
    let word = match kind {
        Kind::Pdf => "PDF",
        Kind::Sheet => "XLS",
        Kind::Word => "DOC",
        Kind::Slides => "PPT",
        Kind::Archive => "ZIP",
        _ => "",
    };
    if !word.is_empty() && r.h >= 44.0 {
        ui.center(word, page, 11.0 * k, 700, ink);
        return;
    }
    let mark = match kind {
        Kind::Image => PICTURE,
        Kind::Video => PLAY,
        Kind::Audio => MUSIC,
        Kind::Sheet => GRID,
        Kind::Archive => ZIP,
        Kind::Code => '\u{E943}',
        Kind::App => '\u{E737}',
        Kind::Font => '\u{E8D2}',
        Kind::Slides => '\u{E786}',
        Kind::Shortcut => LINK,
        Kind::Other => return,
        _ => '\u{E700}',
    };
    ui.icon(mark, page, 19.0 * k, ink);
}
