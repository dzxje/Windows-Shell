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
pub const MINIMISE: char = '\u{E921}';
pub const MAXIMISE: char = '\u{E922}';
pub const RESTORE: char = '\u{E923}';
pub const DESKTOP: char = '\u{E7F4}';
pub const DOWNLOAD: char = '\u{E896}';
pub const DOCUMENT: char = '\u{E8A5}';
pub const PICTURE: char = '\u{EB9F}';
pub const MUSIC: char = '\u{E8D6}';
pub const VIDEO: char = '\u{E714}';
pub const DRIVE: char = '\u{EDA2}';
pub const BIN: char = '\u{E74D}';
pub const CLOUD: char = '\u{E753}';
pub const FOLDER: char = '\u{E8B7}';
const FOLDER_FILL: char = '\u{E8D5}';
const PAGE: char = '\u{E7C3}';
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

/// The colour of a kind on dark and on light glass.
fn colour(kind: Kind, dark: bool) -> Color {
    let (d, l) = match kind {
        Kind::Folder => (0xf5c16c, 0xa8650a),
        Kind::Pdf => (0xf87171, 0xc62828),
        Kind::Image => (0x5eead4, 0x0f766e),
        Kind::Video => (0xa78bfa, 0x6d28d9),
        Kind::Audio => (0xf9a8d4, 0xbe185d),
        Kind::Sheet => (0x4ade80, 0x15803d),
        Kind::Word => (0x7fb0ff, 0x1d4ed8),
        Kind::Slides => (0xfb9f5b, 0xc2410c),
        Kind::Archive => (0xe5c76b, 0x92700c),
        Kind::App => (0x9cc3d5, 0x35657d),
        _ => (0xc6c6d2, 0x55555f),
    };
    rgb(if dark { d } else { l })
}

/// A folder or a page in the colour of its kind, filling a square.
pub fn file(ui: &Ui, kind: Kind, r: Rect, dim: f32) {
    let col = colour(kind, ui.c.dark).alpha(dim);
    let size = r.h * 0.86;
    if kind == Kind::Folder {
        ui.icon(FOLDER_FILL, r, size, col.alpha(0.24 * dim));
        ui.icon(FOLDER, r, size, col);
        return;
    }
    ui.icon(PAGE, r, size, col);
    let mark = match kind {
        Kind::Image => Some(PICTURE),
        Kind::Video => Some(PLAY),
        Kind::Audio => Some(MUSIC),
        Kind::Sheet => Some(GRID),
        Kind::Archive => Some(ZIP),
        Kind::Code => Some('\u{E943}'),
        Kind::App => Some('\u{E737}'),
        Kind::Font => Some('\u{E8D2}'),
        Kind::Slides => Some('\u{E786}'),
        Kind::Shortcut => Some(LINK),
        Kind::Other => None,
        _ => Some('\u{E700}'),
    };
    if let Some(mark) = mark {
        ui.icon(mark, rect(r.x, r.y + r.h * 0.12, r.w, r.h), r.h * 0.34, col);
    }
}
