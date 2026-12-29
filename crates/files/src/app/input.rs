//! What arrives from the window, and the mouse: what is under the pointer, and what a press or a drag does there.
use super::App;
use crate::screen::{self, Pane};
use crate::state::{Act, Field, Role, Spot};
use crate::views::{self, list};
use crate::win::{self, Button, Ev, Keys};
use crate::{dnd, uia};
use files_core::layout::{thumb, thumb_drag, ROW};
use files_core::path::Place;
use files_core::select::Mods;
use files_core::tabs::View;
use smooth_core::edit::TextBox;
use smooth_shapes::{rect, Rect};
use std::collections::HashSet;
use window::lights::Light;

/// What the held button is doing.
#[derive(Default)]
enum Drag {
    #[default]
    None,
    /// On a button: it acts when let go on it.
    Press(Act, Rect),
    Tab {
        from: usize,
        x: f32,
        moving: bool,
    },
    Row {
        row: usize,
        at: (i32, i32),
        /// Let go without dragging, only this row stays selected.
        deferred: bool,
    },
    /// A rectangle from a point of the folder.
    Band {
        start: (f32, f32),
        base: HashSet<String>,
        toggle: bool,
    },
    Thumb {
        y: f32,
        scroll: f32,
    },
    Text(Field),
}

#[derive(Default)]
pub struct Mouse {
    /// In DIPs of the window.
    at: Option<(f32, f32)>,
    drag: Drag,
    /// The window's size has been taken at least once.
    pub sized: bool,
    /// The highlight is on the maximise button.
    on_max: bool,
}

/// What is at a point.
enum Under {
    Spot(Spot),
    Row(usize),
    /// The box a name is being typed in.
    NameBox(Rect),
    /// The list where there is no row.
    Empty,
    Nothing,
}

impl App {
    pub(super) fn event(&mut self, e: Ev) {
        let k = self.screen.scale;
        let dip = |x: i32, y: i32| (x as f32 / k, y as f32 / k);
        match e {
            Ev::Size(w, h, maximised) => self.resize(w, h, maximised),
            Ev::Dpi => {
                self.st.pictures.ready.clear();
                self.mouse.sized = false;
                let (w, h) = win::client_size(self.window);
                self.resize(w, h, self.st.maximised);
            }
            Ev::Move(x, y) => {
                self.mouse.on_max = false;
                self.mouse.at = Some(dip(x, y));
                self.moved(x, y);
            }
            Ev::Leave => {
                if matches!(self.mouse.drag, Drag::None) {
                    self.mouse.at = None;
                    let _ = self.screen.hover(None);
                    self.lights(false, None);
                }
            }
            Ev::Press(b, x, y, keys) => {
                self.mouse.at = Some(dip(x, y));
                self.press(b, dip(x, y), (x, y), keys);
            }
            Ev::Double(x, y, keys) => {
                self.mouse.at = Some(dip(x, y));
                self.double(dip(x, y), (x, y), keys);
            }
            Ev::Release(b, x, y, keys) => {
                self.mouse.at = Some(dip(x, y));
                self.release(b, dip(x, y), keys);
            }
            Ev::History(forward) => {
                self.close_menu();
                self.act(if forward { Act::Forward } else { Act::Back });
            }
            Ev::Lost => self.drop_drag(),
            Ev::Wheel(delta) => self.wheel(delta),
            Ev::MaxHover(true) => {
                let _ = self.screen.hover(None);
                self.mouse.on_max = true;
                self.lights(true, self.st.light_down);
            }
            Ev::MaxHover(false) => {
                // It may arrive after the pointer is already on something else.
                if std::mem::take(&mut self.mouse.on_max) {
                    let _ = self.screen.hover(None);
                    self.lights(false, None);
                }
            }
            Ev::MaxDown => self.lights(true, Some(Light::Zoom)),
            Ev::Maximise => {
                self.lights(self.st.lights_over, None);
                win::toggle_maximise(self.window);
            }
            Ev::Key(vk, keys) => self.key(vk, keys),
            Ev::Char(c) => self.char(c),
            Ev::Ime(i) => self.ime(i),
            Ev::Active(on) => {
                self.st.inactive = !on;
                self.dirty |= screen::TOP_PANE;
                if !on {
                    self.close_menu();
                } else {
                    self.clipboard_changed();
                }
            }
            Ev::Settings => self.restyle(),
            Ev::Clipboard => self.clipboard_changed(),
            Ev::Drives => self.places(),
            Ev::Timer => {
                if self.st.toast.take().is_some() {
                    self.dirty |= screen::FLOAT;
                }
            }
            Ev::Close => self.close(),
            Ev::Over(at) => self.over(at.map(|(x, y, keys)| (dip(x, y), keys))),
            Ev::Dropped { paths, into, moving } => {
                let lent = dnd::on_loan(&paths);
                let job = self.transfer(paths, into, moving, false);
                // Added to those of an earlier drop, whose files may still be on their way.
                self.held.extend(job.filter(|_| lent));
                dnd::hold(!self.held.is_empty());
            }
            Ev::Ask(uia::Ask::Press(Act::Row(row))) => {
                self.select_row(row);
                self.open();
            }
            Ev::Ask(uia::Ask::Press(act)) => self.act(act),
            Ev::Ask(uia::Ask::Focus(Act::Row(row))) => self.select_row(row),
            Ev::Ask(uia::Ask::Focus(_)) => {}
        }
    }

    /// The window's buttons look different: the pane with them is painted again, and only then.
    fn lights(&mut self, over: bool, down: Option<Light>) {
        if (over, down) != (self.st.lights_over, self.st.light_down) {
            (self.st.lights_over, self.st.light_down) = (over, down);
            self.dirty |= screen::TOP_PANE;
        }
    }

    /// A row's place in the window.
    pub(super) fn cell(&self, row: usize) -> Option<Rect> {
        let body = self.body_in_window();
        Some(self.flow.cell(row)?.offset(body.x, body.y - self.st.tabs.active().scroll))
    }

    fn name_box(&self) -> Option<Rect> {
        let key = &self.st.rename.as_ref()?.key;
        let row = self.st.folder().keys.iter().position(|k| k == key)?;
        let cell = self.cell(row)?;
        let body = self.body_in_window();
        // The box is laid out from the card's left edge, as the rows are.
        let b = list::rename_box(&self.st, cell.offset(-body.x, 0.0), self.st.view() == View::Grid).offset(body.x, 0.0);
        body.contains(b.x + 1.0, b.cy()).then_some(b)
    }

    fn under(&self, (x, y): (f32, f32)) -> Under {
        if let Some(b) = self.name_box().filter(|b| b.contains(x, y)) {
            return Under::NameBox(b);
        }
        for pane in [Pane::Float, Pane::Details, Pane::Top, Pane::Side, Pane::Card] {
            if let Some(s) = self.screen.spot_in(pane, x, y) {
                return Under::Spot(s.clone());
            }
        }
        let body = self.body_in_window();
        if !body.contains(x, y) {
            return Under::Nothing;
        }
        match self.flow.hit(x - body.x, y - body.y + self.st.tabs.active().scroll) {
            Some(row) => Under::Row(row),
            None => Under::Empty,
        }
    }

    /// The part of a row that shows, and how round its highlight is.
    fn row_glow(&self, row: usize) -> Option<(Rect, f32)> {
        let body = self.body_in_window();
        let c = self.cell(row)?;
        let top = c.y.max(body.y);
        Some((rect(c.x, top, c.w, (c.bottom().min(body.bottom()) - top).max(0.0)), if self.st.view() == View::Grid { 10.0 } else { 8.0 }))
    }

    fn highlight(&mut self) {
        // On the green button the pointer is in Windows' part, and where it was last is out of date.
        if self.mouse.on_max {
            return;
        }
        let Some(at) = self.mouse.at else {
            let _ = self.screen.hover(None);
            self.lights(false, None);
            return;
        };
        let glow = |s: &Spot| s.glow.map(|q| (s.r, q));
        let over = self.st.menu.is_none() && matches!(self.under(at), Under::Spot(s) if s.act.light().is_some());
        self.lights(over, self.st.light_down);
        if let Some(m) = &self.st.menu {
            let spot = self.screen.spot_in(Pane::Menu, at.0, at.1);
            let _ = self.screen.hover(spot.and_then(glow));
            let focus = spot.and_then(|s| m.items.iter().position(|i| i.act == s.act));
            if focus.is_none() && !self.screen.menu_rect.contains(at.0, at.1) {
                let _ = self.screen.hover(None);
            }
            win::text_cursor(false);
            return;
        }
        let under = self.under(at);
        win::text_cursor(matches!(&under, Under::NameBox(_)) || matches!(&under, Under::Spot(s) if s.role == Role::Field));
        let shown = match under {
            Under::Spot(s) => glow(&s),
            Under::Row(row) => {
                let selected = self.st.folder().keys.get(row).is_some_and(|k| self.st.folder().sel.is_selected(k));
                self.row_glow(row).filter(|_| !selected)
            }
            _ => None,
        };
        let _ = self.screen.hover(shown);
    }

    /// Puts the caret where a field was clicked.
    fn place_caret(&mut self, field: Field, r: Rect, x: f32, select: bool) {
        let shared = self.screen.gfx.shared.clone();
        let (left, width) = match field {
            Field::Path => (r.x + 16.0, r.w - 32.0),
            Field::Search => (r.x + 37.0, r.w - 37.0 - if self.st.folder().query.text.is_empty() { 10.0 } else { 34.0 }),
            Field::Rename => (r.x + 8.0, r.w - 16.0),
        };
        let put = |t: &mut TextBox| {
            let at = views::char_at(&shared, t, x - left, width, 13.0);
            t.place(at, select);
        };
        match field {
            Field::Path => put(&mut self.st.path),
            Field::Search => put(&mut self.st.folder_mut().query),
            Field::Rename => {
                if let Some(r) = &mut self.st.rename {
                    put(&mut r.field);
                }
            }
        }
        self.dirty |= if field == Field::Rename { screen::LIST } else { screen::TOP_PANE };
    }

    fn field_rect(&self, field: Field) -> Option<Rect> {
        match field {
            Field::Rename => self.name_box(),
            Field::Path => self.screen.spots(Pane::Top).iter().find(|s| s.act == Act::PathField).map(|s| s.r),
            Field::Search => self.screen.spots(Pane::Top).iter().find(|s| s.act == Act::SearchField).map(|s| s.r),
        }
    }

    /// Ends the typing in the path or search field; a name being typed is taken. False when it cannot be.
    pub(super) fn leave_field(&mut self) -> bool {
        if !self.settle_rename() {
            return false;
        }
        if self.st.field.take().is_some() {
            self.dirty |= screen::TOP_PANE;
        }
        true
    }

    fn on_scrollbar(&self, (x, y): (f32, f32)) -> bool {
        let body = self.body_in_window();
        x >= body.right() - 12.0 && x < body.right() && y >= body.y && y < body.bottom() && self.flow.height > body.h
    }

    fn press(&mut self, button: Button, at: (f32, f32), px: (i32, i32), keys: Keys) {
        self.mouse.drag = Drag::None;
        self.layout();
        if self.st.menu.is_some() {
            match self.screen.spot_in(Pane::Menu, at.0, at.1) {
                Some(s) if button == Button::Left => self.mouse.drag = Drag::Press(s.act.clone(), s.r),
                _ if self.screen.menu_rect.contains(at.0, at.1) => {}
                _ => self.close_menu(),
            }
            return;
        }
        match button {
            Button::Left => {}
            Button::Right => return self.right_press(at),
            Button::Middle => return,
        }
        if self.on_scrollbar(at) && !matches!(self.under(at), Under::Spot(_)) {
            if !self.leave_field() {
                return;
            }
            let body = self.body_in_window();
            let scroll = self.st.tabs.active().scroll;
            if let Some((top, len)) = thumb(scroll, self.flow.height, body.h, body.h - 8.0) {
                let y = at.1 - body.y - 4.0;
                if y < top {
                    self.scroll_to(scroll - body.h, true);
                } else if y > top + len {
                    self.scroll_to(scroll + body.h, true);
                } else {
                    self.mouse.drag = Drag::Thumb { y: at.1, scroll };
                }
            }
            return;
        }
        match self.under(at) {
            Under::NameBox(r) => {
                self.place_caret(Field::Rename, r, at.0, keys.shift);
                self.mouse.drag = Drag::Text(Field::Rename);
            }
            Under::Spot(s) => {
                // The window's own buttons work whatever is being typed.
                if let Some(light) = s.act.light() {
                    self.lights(true, Some(light));
                    self.mouse.drag = Drag::Press(s.act, s.r);
                    return;
                }
                let field = match s.act {
                    Act::PathField => Some(Field::Path),
                    Act::SearchField => Some(Field::Search),
                    _ => None,
                };
                if let Some(field) = field {
                    let was = self.st.field == Some(field);
                    if !was {
                        if !self.leave_field() {
                            return;
                        }
                        self.act(s.act);
                    }
                    self.place_caret(field, s.r, at.0, was && keys.shift);
                    self.mouse.drag = Drag::Text(field);
                    return;
                }
                if !self.leave_field() {
                    return;
                }
                match s.act {
                    Act::TabSelect(i) => {
                        self.switch_tab(i);
                        self.mouse.drag = Drag::Tab { from: i, x: at.0, moving: false };
                    }
                    Act::None => {}
                    act => self.mouse.drag = Drag::Press(act, s.r),
                }
            }
            Under::Row(row) => {
                if !self.leave_field() {
                    return;
                }
                let mods = Mods { ctrl: keys.ctrl, shift: keys.shift };
                let f = self.st.folder_mut();
                let selected = f.keys.get(row).is_some_and(|k| f.sel.is_selected(k));
                let deferred = selected && !mods.ctrl && !mods.shift;
                if !deferred {
                    let keys = std::mem::take(&mut f.keys);
                    f.sel.click(&keys, row, mods);
                    f.keys = keys;
                    self.selection_changed();
                }
                self.mouse.drag = Drag::Row { row, at: px, deferred };
            }
            Under::Empty => {
                if !self.leave_field() {
                    return;
                }
                let body = self.body_in_window();
                let start = (at.0 - body.x, at.1 - body.y + self.st.tabs.active().scroll);
                let f = self.st.folder_mut();
                if !keys.ctrl && !keys.shift {
                    f.sel.clear();
                }
                self.mouse.drag = Drag::Band { start, base: f.sel.snapshot(), toggle: keys.ctrl };
                self.selection_changed();
            }
            Under::Nothing => {
                self.leave_field();
            }
        }
    }

    fn right_press(&mut self, at: (f32, f32)) {
        let under = self.under(at);
        if matches!(under, Under::NameBox(_)) || !self.leave_field() {
            return;
        }
        match under {
            Under::Row(row) => {
                let f = self.st.folder_mut();
                if f.keys.get(row).is_some_and(|k| !f.sel.is_selected(k)) {
                    let key = f.keys[row].clone();
                    f.sel.only(&key);
                }
                self.selection_changed();
            }
            Under::Empty => {
                self.st.folder_mut().sel.clear();
                self.selection_changed();
            }
            _ => {}
        }
    }

    fn double(&mut self, at: (f32, f32), px: (i32, i32), keys: Keys) {
        if self.st.menu.is_some() {
            return self.press(Button::Left, at, px, keys);
        }
        match self.under(at) {
            Under::Row(row) if !keys.ctrl && !keys.shift => {
                if self.leave_field() {
                    self.select_row(row);
                    self.open();
                }
            }
            Under::NameBox(_) => {
                if let Some(r) = &mut self.st.rename {
                    r.field.select_all();
                    self.dirty |= screen::LIST;
                }
            }
            Under::Spot(s) if s.role == Role::Field && self.st.field.is_some() => {
                match self.st.field {
                    Some(Field::Path) => self.st.path.select_all(),
                    Some(Field::Search) => self.st.folder_mut().query.select_all(),
                    _ => {}
                }
                self.dirty |= screen::TOP_PANE;
            }
            // Twice on a button is two presses.
            _ => self.press(Button::Left, at, px, keys),
        }
    }

    fn moved(&mut self, x: i32, y: i32) {
        let Some(at) = self.mouse.at else { return };
        match &mut self.mouse.drag {
            Drag::None => self.highlight(),
            Drag::Press(..) => self.highlight(),
            Drag::Tab { from, x: start, moving } => {
                *moving |= (at.0 - *start).abs() > 8.0;
                let (from, moving) = (*from, *moving);
                let over = self.screen.spots(Pane::Top).iter().find_map(|s| match s.act {
                    Act::TabSelect(i) if at.0 >= s.r.x && at.0 < s.r.right() => Some(i),
                    _ => None,
                });
                if let Some(to) = over.filter(|&to| moving && to != from) {
                    if self.move_tab(from, to) {
                        if let Drag::Tab { from, .. } = &mut self.mouse.drag {
                            *from = to;
                        }
                        let _ = self.screen.hover(None);
                        // The tabs are where they are drawn before the pointer moves again.
                        self.flush();
                    }
                }
            }
            Drag::Row { at: start, .. } => {
                let far = win::drag_distance();
                if (x - start.0).abs() > far || (y - start.1).abs() > far {
                    self.mouse.drag = Drag::None;
                    self.drag_out();
                }
            }
            Drag::Band { .. } => self.band(at),
            Drag::Thumb { y: start, scroll } => {
                let (start, scroll) = (*start, *scroll);
                let view = self.view_height();
                let to = thumb_drag(scroll, at.1 - start, self.flow.height, view, view - 8.0);
                self.scroll_to(to, false);
            }
            Drag::Text(field) => {
                let field = *field;
                if let Some(r) = self.field_rect(field) {
                    self.place_caret(field, r, at.0, true);
                }
            }
        }
    }

    fn drag_out(&mut self) {
        let paths = self.st.selected_paths();
        if paths.is_empty() || *self.st.place() == Place::Drives {
            return;
        }
        let _ = self.screen.hover(None);
        // Only files of one folder can be taken at once. The dragging itself starts when this is done.
        self.out = Some(paths);
    }

    fn band(&mut self, at: (f32, f32)) {
        let body = self.body_in_window();
        // Pulled past the top or the bottom the folder comes along, as long as the pointer moves.
        let past = if at.1 < body.y { at.1 - body.y } else { (at.1 - body.bottom()).max(0.0) };
        if past != 0.0 {
            let to = self.st.tabs.active().scroll + past.clamp(-ROW * 2.0, ROW * 2.0);
            self.scroll_to(to, false);
        }
        let scroll = self.st.tabs.active().scroll;
        let Drag::Band { start, base, toggle } = &self.mouse.drag else { return };
        let end = ((at.0 - body.x).clamp(0.0, body.w), (at.1.clamp(body.y, body.bottom()) - body.y) + scroll);
        let under = self.flow.under(*start, end);
        let f = &mut self.st.folders[self.st.tabs.active_index()];
        let keys = std::mem::take(&mut f.keys);
        f.sel.set_range(&keys, under, base, *toggle);
        f.keys = keys;
        let (x0, x1) = (start.0.min(end.0), start.0.max(end.0));
        let top = (start.1.min(end.1) - scroll).max(0.0);
        let bottom = (start.1.max(end.1) - scroll).min(body.h);
        let shown = rect(body.x + x0, body.y + top, x1 - x0, (bottom - top).max(0.0));
        let _ = self.screen.band((shown.w > 2.0 || shown.h > 2.0).then_some(shown));
        let _ = self.screen.hover(None);
        self.selection_changed();
    }

    fn drop_drag(&mut self) {
        if matches!(self.mouse.drag, Drag::Band { .. }) {
            let _ = self.screen.band(None);
        }
        self.mouse.drag = Drag::None;
        self.lights(self.st.lights_over, None);
    }

    fn release(&mut self, button: Button, at: (f32, f32), keys: Keys) {
        match button {
            Button::Left => {
                self.lights(self.st.lights_over, None);
                let drag = std::mem::take(&mut self.mouse.drag);
                match drag {
                    Drag::Press(act, r) if r.contains(at.0, at.1) => match self.st.menu.as_ref().map(|m| m.at) {
                        Some(_) if act == Act::None => {}
                        Some(from) => {
                            self.close_menu();
                            if act == Act::WindowsMenu {
                                self.windows_menu(from);
                            } else {
                                self.act(act);
                            }
                        }
                        None => self.act(act),
                    },
                    Drag::Row { row, deferred: true, .. } => self.select_row(row),
                    Drag::Band { .. } => {
                        let _ = self.screen.band(None);
                    }
                    _ => {}
                }
            }
            Button::Right => {
                if self.st.menu.is_some() || self.st.rename.is_some() {
                    return;
                }
                if matches!(self.under(at), Under::Row(_) | Under::Empty) {
                    if keys.shift {
                        self.windows_menu(at);
                    } else {
                        self.context_menu(at);
                    }
                }
            }
            Button::Middle => {
                if self.st.menu.is_some() {
                    return;
                }
                match self.under(at) {
                    Under::Spot(s) => match s.act {
                        Act::TabSelect(i) | Act::TabClose(i) => self.close_tab(i),
                        Act::Go(place) => self.new_tab(place, false),
                        _ => {}
                    },
                    Under::Row(row) => {
                        let dir = self.st.folder().entry(row).filter(|e| e.is_dir()).and_then(|_| self.st.path_of(row));
                        if let Some(dir) = dir {
                            self.new_tab(Place::Dir(dir), false);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// The folder at a point that files can be let go on, and where to show that: a row, a place at the side, a part of the
    /// path or a tab.
    fn folder_at(&self, at: (f32, f32)) -> Option<(String, Rect)> {
        if self.st.menu.is_some() {
            return None;
        }
        match self.under(at) {
            Under::Row(row) => {
                self.st.folder().entry(row).filter(|e| e.is_dir())?;
                let (r, _) = self.row_glow(row)?;
                Some((self.st.path_of(row)?, r))
            }
            Under::Spot(s) => {
                let place = match &s.act {
                    Act::Go(place) => place,
                    Act::TabSelect(i) => self.st.tabs.all().get(*i)?.place(),
                    _ => return None,
                };
                let Place::Dir(dir) = place else { return None };
                Some((dir.clone(), s.r))
            }
            _ => None,
        }
    }

    /// Files are dragged over the window: says where they would go, and shows it.
    fn over(&mut self, at: Option<((f32, f32), Keys)>) {
        let Some((at, keys)) = at else {
            let _ = self.screen.band(None);
            return dnd::set_target(None);
        };
        self.layout();
        if let Some((dir, r)) = self.folder_at(at) {
            // On a folder that cannot take them they do not go into the one around it either.
            let fits = dnd::fits(&dir, keys);
            let _ = self.screen.band(fits.then_some(r));
            return dnd::set_target(fits.then_some(dir));
        }
        let _ = self.screen.band(None);
        // Anywhere else they go into the folder that shows, unless they come from this window: from search results that would move them.
        let card = self.body_in_window().contains(at.0, at.1) || self.st.panes().card.contains(at.0, at.1);
        dnd::set_target(self.st.dir().filter(|_| card && self.out.is_none()).map(str::to_string));
    }

    pub(super) fn scroll_to(&mut self, to: f32, smooth: bool) {
        self.layout();
        let view = self.view_height();
        let old = self.st.tabs.active().scroll;
        let to = self.flow.clamp(to, view);
        if to == old {
            return;
        }
        self.st.tabs.active_mut().scroll = to;
        self.st.now = crate::look::now();
        if self.screen.tiles_at(&self.st, &self.flow, to, smooth.then_some(old), false).is_err() {
            self.dirty = screen::ALL;
        }
        let caret = self.screen.caret_at(&self.st);
        let _ = self.screen.place_caret(caret);
        self.pictures();
    }

    /// Scrolls as little as needed to show a row.
    pub(super) fn reveal(&mut self, row: usize) {
        self.layout();
        let to = self.flow.reveal(row, self.st.tabs.active().scroll, self.view_height());
        self.scroll_to(to, false);
    }

    fn wheel(&mut self, delta: i32) {
        self.close_menu();
        let lines = win::wheel_lines();
        let notch = if lines == u32::MAX { self.view_height() } else { lines as f32 * ROW };
        let to = self.st.tabs.active().scroll - delta as f32 / 120.0 * notch;
        self.scroll_to(to, true);
        if matches!(self.mouse.drag, Drag::Band { .. }) {
            if let Some(at) = self.mouse.at {
                self.band(at);
            }
        } else {
            self.highlight();
        }
    }
}
