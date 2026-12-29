//! Which key does what. Keys are Windows' virtual key codes.
use crate::layout::Dir;
use crate::select::Mods;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    NewTab,
    CloseTab,
    ReopenTab,
    NextTab,
    PrevTab,
    /// Ctrl+1 to Ctrl+8, counted from 0.
    Tab(usize),
    /// Ctrl+9.
    LastTab,
    Back,
    Forward,
    Up,
    EditPath,
    Search,
    Hidden,
    NewFolder,
    Copy,
    Cut,
    Paste,
    Delete,
    DeleteForever,
    Undo,
    Rename,
    SelectAll,
    Open,
    Properties,
    Menu,
    Escape,
    /// Space.
    Toggle,
    Refresh,
    Move(Dir, Mods),
}

pub fn command(vk: u16, ctrl: bool, shift: bool, alt: bool) -> Option<Cmd> {
    let go = |dir| Some(Cmd::Move(dir, Mods { ctrl, shift }));
    if alt && !ctrl {
        return match vk {
            0x25 => Some(Cmd::Back),
            0x27 => Some(Cmd::Forward),
            0x26 => Some(Cmd::Up),
            0x0D => Some(Cmd::Properties),
            _ => None,
        };
    }
    // AltGr arrives as Ctrl and Alt: it writes characters and commands nothing.
    if alt {
        return None;
    }
    match (vk, ctrl, shift) {
        (0x08, false, false) => Some(Cmd::Back),
        (0x09, true, false) => Some(Cmd::NextTab),
        (0x09, true, true) => Some(Cmd::PrevTab),
        (0x0D, false, _) => Some(Cmd::Open),
        (0x1B, ..) => Some(Cmd::Escape),
        (0x20, _, _) => Some(Cmd::Toggle),
        (0x21, ..) => go(Dir::PageUp),
        (0x22, ..) => go(Dir::PageDown),
        (0x23, ..) => go(Dir::End),
        (0x24, ..) => go(Dir::Home),
        (0x25, ..) => go(Dir::Left),
        (0x26, ..) => go(Dir::Up),
        (0x27, ..) => go(Dir::Right),
        (0x28, ..) => go(Dir::Down),
        (0x2E, false, false) => Some(Cmd::Delete),
        (0x2E, false, true) => Some(Cmd::DeleteForever),
        (0x31..=0x38, true, false) => Some(Cmd::Tab((vk - 0x31) as usize)),
        (0x39, true, false) => Some(Cmd::LastTab),
        (0x41, true, false) => Some(Cmd::SelectAll),
        (0x43, true, false) => Some(Cmd::Copy),
        (0x46, true, false) => Some(Cmd::Search),
        (0x48, true, false) => Some(Cmd::Hidden),
        (0x4C, true, false) => Some(Cmd::EditPath),
        (0x4E, true, true) => Some(Cmd::NewFolder),
        (0x54, true, false) => Some(Cmd::NewTab),
        (0x54, true, true) => Some(Cmd::ReopenTab),
        (0x56, true, false) => Some(Cmd::Paste),
        (0x57, true, false) => Some(Cmd::CloseTab),
        (0x58, true, false) => Some(Cmd::Cut),
        (0x5A, true, false) => Some(Cmd::Undo),
        (0x5D, false, false) | (0x79, false, true) => Some(Cmd::Menu),
        (0x71, false, false) => Some(Cmd::Rename),
        (0x73, false, false) => Some(Cmd::EditPath),
        (0x74, false, false) => Some(Cmd::Refresh),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_of_the_list() {
        let c = |vk| command(vk, true, false, false);
        assert_eq!(c(0x54), Some(Cmd::NewTab));
        assert_eq!(command(0x54, true, true, false), Some(Cmd::ReopenTab));
        assert_eq!(c(0x31), Some(Cmd::Tab(0)));
        assert_eq!(c(0x39), Some(Cmd::LastTab));
        assert_eq!(command(0x2E, false, true, false), Some(Cmd::DeleteForever));
        assert_eq!(command(0x25, false, false, true), Some(Cmd::Back));
        assert_eq!(command(0x0D, false, false, true), Some(Cmd::Properties));
        assert_eq!(command(0x26, false, true, false), Some(Cmd::Move(Dir::Up, Mods { ctrl: false, shift: true })));
    }
    #[test]
    fn typing_is_left_alone() {
        assert_eq!(command(0x41, false, false, false), None);
        assert_eq!(command(0x41, true, false, true), None, "AltGr");
        assert_eq!(command(0x56, false, true, false), None);
    }
}
