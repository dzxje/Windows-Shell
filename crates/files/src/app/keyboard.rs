//! The keyboard: the menu, the fields being typed in, and the list.
use super::App;
use crate::os::clip;
use crate::screen;
use crate::state::{Act, Field};
use crate::win::{self, Ime, Keys};
use files_core::keys::{command, Cmd};
use files_core::layout::Dir;
use files_core::path;
use files_core::tabs::View;
use smooth_core::edit::{Move, TextBox};

impl App {
    fn menu_key(&mut self, vk: u16) {
        let Some(m) = &mut self.st.menu else { return };
        let on: Vec<usize> = m.items.iter().enumerate().filter(|(_, i)| !i.off).map(|(n, _)| n).collect();
        let now = m.focus.and_then(|f| on.iter().position(|&n| n == f));
        let step = |by: usize| on.get(now.map_or(if by == 1 { 0 } else { on.len().saturating_sub(1) }, |p| (p + by) % on.len().max(1))).copied();
        match vk {
            0x26 => m.focus = step(on.len().saturating_sub(1)),
            0x28 => m.focus = step(1),
            0x24 => m.focus = on.first().copied(),
            0x23 => m.focus = on.last().copied(),
            0x0D | 0x20 => {
                let Some(act) = m.focus.and_then(|f| m.items.get(f)).map(|i| i.act.clone()) else { return };
                let at = m.at;
                self.close_menu();
                if act == Act::WindowsMenu {
                    self.windows_menu(at);
                } else {
                    self.act(act);
                }
                return;
            }
            0x1B | 0x25 | 0x09 | 0x5D => return self.close_menu(),
            _ => return,
        }
        self.dirty |= screen::MENU;
    }

    /// The field that has the keyboard.
    fn text_box(&mut self) -> Option<&mut TextBox> {
        match self.st.field? {
            Field::Path => Some(&mut self.st.path),
            Field::Search => Some(&mut self.st.folder_mut().query),
            Field::Rename => self.st.rename.as_mut().map(|r| &mut r.field),
        }
    }

    /// The text of the field changed.
    fn typed(&mut self) {
        match self.st.field {
            Some(Field::Path) => self.dirty |= screen::TOP_PANE,
            Some(Field::Search) => self.query_changed(),
            Some(Field::Rename) => {
                if let Some(r) = &mut self.st.rename {
                    r.error = None;
                }
                self.dirty |= screen::LIST;
            }
            None => {}
        }
    }

    /// A key while a field has the keyboard. False when it is not the field's.
    fn field_key(&mut self, field: Field, vk: u16, keys: Keys) -> bool {
        // AltGr types characters.
        let ctrl = keys.ctrl && !keys.alt;
        let shift = keys.shift;
        let repaint = if field == Field::Rename { screen::LIST } else { screen::TOP_PANE };
        let composing = self.text_box().is_some_and(|t| t.composing());
        match vk {
            0x1B => match field {
                Field::Rename => self.cancel_rename(),
                Field::Path => {
                    self.st.field = None;
                    self.dirty |= repaint;
                }
                Field::Search => {
                    self.st.field = None;
                    self.clear_search();
                    self.dirty |= repaint;
                }
            },
            0x0D => match field {
                Field::Rename => {
                    self.commit_rename();
                }
                Field::Path => self.commit_path(),
                Field::Search => self.search_deeper(),
            },
            0x25 | 0x27 | 0x24 | 0x23 => {
                let to = match vk {
                    0x25 if ctrl => Move::WordLeft,
                    0x25 => Move::Left,
                    0x27 if ctrl => Move::WordRight,
                    0x27 => Move::Right,
                    0x24 => Move::Start,
                    _ => Move::End,
                };
                if let Some(t) = self.text_box() {
                    t.go(to, shift);
                }
                self.dirty |= repaint;
            }
            0x08 | 0x2E if !composing => {
                let how = match (vk, ctrl) {
                    (0x08, true) => Move::WordLeft,
                    (0x08, false) => Move::Left,
                    (_, true) => Move::WordRight,
                    _ => Move::Right,
                };
                if let Some(t) = self.text_box() {
                    t.delete(how);
                }
                self.typed();
            }
            0x41 if ctrl => {
                if let Some(t) = self.text_box() {
                    t.select_all();
                }
                self.dirty |= repaint;
            }
            0x43 | 0x58 if ctrl => {
                let text = self.text_box().map(|t| t.selected()).unwrap_or_default();
                if !text.is_empty() && clip::put_text(self.window, &text) && vk == 0x58 {
                    if let Some(t) = self.text_box() {
                        t.delete(Move::Left);
                    }
                    self.typed();
                }
            }
            0x56 if ctrl => {
                if let Some(text) = clip::text_of(self.window) {
                    if let Some(t) = self.text_box() {
                        t.insert(&text);
                    }
                    self.typed();
                }
            }
            // Down or Tab goes from the search to what it found.
            0x28 | 0x09 if field == Field::Search && !ctrl => {
                self.st.field = None;
                self.dirty |= repaint;
                if vk == 0x28 {
                    return false;
                }
            }
            0x09 if !ctrl => {}
            _ => return false,
        }
        true
    }

    pub(super) fn key(&mut self, vk: u16, keys: Keys) {
        if self.st.menu.is_some() {
            return self.menu_key(vk);
        }
        if let Some(field) = self.st.field {
            if self.field_key(field, vk, keys) {
                return;
            }
            let Some(cmd) = command(vk, keys.ctrl, keys.shift, keys.alt) else { return };
            // The other keys that matter while typing are those of the tabs and of the fields themselves.
            let pass = matches!(cmd, Cmd::NewTab | Cmd::CloseTab | Cmd::NextTab | Cmd::PrevTab | Cmd::Tab(_) | Cmd::LastTab | Cmd::EditPath | Cmd::Search | Cmd::Move(Dir::Down, _));
            if pass && self.leave_field() {
                self.run(cmd);
            }
            return;
        }
        if let Some(cmd) = command(vk, keys.ctrl, keys.shift, keys.alt) {
            self.run(cmd);
        }
    }

    fn run(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::NewTab => self.act(Act::NewTab),
            Cmd::CloseTab => self.close_tab(self.st.tabs.active_index()),
            Cmd::ReopenTab => self.reopen_tab(),
            Cmd::NextTab => self.cycle_tab(false),
            Cmd::PrevTab => self.cycle_tab(true),
            Cmd::Tab(i) => self.switch_tab(i),
            Cmd::LastTab => self.switch_tab(self.st.tabs.len() - 1),
            Cmd::Back => self.act(Act::Back),
            Cmd::Forward => self.act(Act::Forward),
            Cmd::Up => self.act(Act::Up),
            Cmd::EditPath => self.edit_path(),
            Cmd::Search => {
                if self.st.panes().search_w > 0.0 {
                    self.act(Act::SearchField);
                    self.st.folder_mut().query.select_all();
                }
            }
            Cmd::Hidden => self.act(Act::ToggleHidden),
            Cmd::NewFolder => self.act(Act::NewFolder),
            Cmd::Copy => self.act(Act::Copy),
            Cmd::Cut => self.act(Act::Cut),
            Cmd::Paste => self.act(Act::Paste),
            Cmd::Delete => self.delete(false),
            Cmd::DeleteForever => self.delete(true),
            Cmd::Undo => self.act(Act::Undo),
            Cmd::Rename => self.start_rename(),
            Cmd::SelectAll => self.act(Act::SelectAll),
            Cmd::Open => self.open(),
            Cmd::Properties => self.act(Act::Properties),
            Cmd::Refresh => self.act(Act::Refresh),
            Cmd::Menu => {
                let f = self.st.folder();
                let body = self.body_in_window();
                let cell = f.sel.focused_row(&f.keys).and_then(|r| self.cell(r));
                let at = cell.map_or((body.x + 24.0, body.y + 24.0), |c| (c.x + 40.0, c.bottom().clamp(body.y, body.bottom())));
                self.context_menu(at);
            }
            Cmd::Escape => {
                if !self.st.folder().query.text.is_empty() || self.st.folder().search.is_some() {
                    self.clear_search();
                } else {
                    self.st.folder_mut().sel.clear();
                    self.selection_changed();
                }
            }
            Cmd::Toggle => {
                let ctrl = win::keys().ctrl;
                let f = self.st.folder_mut();
                if ctrl {
                    f.sel.toggle_focused();
                } else if let Some(name) = f.sel.focused().map(str::to_string) {
                    if !f.sel.is_selected(&name) {
                        f.sel.only(&name);
                    }
                }
                self.selection_changed();
            }
            Cmd::Move(dir, mods) => {
                if self.st.view() == View::List && matches!(dir, Dir::Left | Dir::Right) {
                    return;
                }
                let view = self.view_height();
                let f = self.st.folder();
                if f.rows.is_empty() {
                    return;
                }
                let row = self.flow.neighbour(f.sel.focused_row(&f.keys), dir, f.rows.len(), view);
                let f = self.st.folder_mut();
                let keys = std::mem::take(&mut f.keys);
                f.sel.move_to(&keys, row, mods);
                f.keys = keys;
                self.reveal(row);
                let _ = self.screen.hover(None);
                self.selection_changed();
            }
        }
    }

    pub(super) fn char(&mut self, c: char) {
        if c.is_control() || self.st.menu.is_some() {
            return;
        }
        if self.st.field.is_some() {
            if let Some(t) = self.text_box() {
                let mut b = [0; 4];
                t.insert(c.encode_utf8(&mut b));
                self.typed();
            }
            return;
        }
        if c == ' ' {
            return;
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let f = self.st.folder_mut();
        let keys = std::mem::take(&mut f.keys);
        // Results of a search are known by their paths; what is typed is a name.
        let found = if f.search.is_none() {
            f.sel.type_ahead(&keys, c, now)
        } else {
            let names: Vec<&str> = keys.iter().map(|k| path::name(k)).collect();
            let row = f.sel.type_ahead(&names, c, now);
            if let Some(row) = row {
                f.sel.only(&keys[row]);
            }
            row
        };
        f.keys = keys;
        if let Some(row) = found {
            self.reveal(row);
            self.selection_changed();
        }
    }

    pub(super) fn ime(&mut self, i: Ime) {
        if self.st.field.is_none() {
            return;
        }
        let commit = matches!(i, Ime::Commit(_));
        if let Some(t) = self.text_box() {
            match i {
                Ime::Preedit(s, at) => t.set_preedit(&s, at),
                Ime::Commit(s) => t.commit_preedit(&s),
                Ime::End => t.end_preedit(),
            }
        }
        if commit {
            self.typed();
        } else {
            self.dirty |= if self.st.field == Some(Field::Rename) { screen::LIST } else { screen::TOP_PANE };
        }
    }
}
