//! What the menus offer. Decided from the state alone.
use crate::state::{Act, Item, Menu, State};
use crate::views::icon;
use crate::words::w;
use files_core::path::Place;
use files_core::sort::Key;

fn item(glyph: char, label: &str, hint: &'static str, act: Act) -> Item {
    Item { glyph: Some(glyph), label: label.into(), hint, act, ..Item::default() }
}
fn after_line(mut i: Item) -> Item {
    i.line = true;
    i
}

/// The order of the folder, under the sort button.
pub fn sort(st: &State) -> Menu {
    let words = w(st.lang());
    let order = st.tabs.active().order;
    let choice = |label: &str, act: Act, on: bool| Item { label: label.into(), act, chosen: Some(on), ..Item::default() };
    let by = |label, key| choice(label, Act::SortBy(key), order.key == key);
    let items = vec![
        by(words.col_name, Key::Name),
        by(words.col_date, Key::Modified),
        by(words.col_kind, Key::Kind),
        by(words.col_size, Key::Size),
        after_line(choice(words.ascending, Act::SortDown(false), !order.down)),
        choice(words.descending, Act::SortDown(true), order.down),
    ];
    Menu { items, at: (st.size.0 - 12.0 - 210.0, 94.0), width: 210.0, focus: None }
}

/// The menu of the selection, or of the folder when nothing is selected. `can_paste` is whether files are on the
/// clipboard.
pub fn context(st: &State, can_paste: bool) -> Vec<Item> {
    let words = w(st.lang());
    let folder = st.folder();
    let rows = folder.selected();
    let drives = *st.place() == Place::Drives;
    let mut items = Vec::new();
    if rows.is_empty() {
        if drives {
            return vec![item(icon::REFRESH, words.refresh, "F5", Act::Refresh)];
        }
        let mut paste = item(icon::PASTE, words.paste, "Ctrl+V", Act::Paste);
        paste.off = !can_paste || st.dir().is_none();
        let mut new = item(icon::NEW_FOLDER, words.new_folder, "Ctrl+Shift+N", Act::NewFolder);
        new.off = st.dir().is_none();
        let mut hidden = item(icon::HIDDEN, words.show_hidden, "Ctrl+H", Act::ToggleHidden);
        hidden.chosen = Some(st.config.hidden);
        items.extend([
            paste,
            new,
            after_line(item(icon::SELECT_ALL, words.select_all, "Ctrl+A", Act::SelectAll)),
            hidden,
            item(icon::REFRESH, words.refresh, "F5", Act::Refresh),
            item(icon::TERMINAL, words.terminal, "", Act::Terminal),
            item(icon::LINK, words.copy_path, "", Act::CopyPath),
            after_line(item(icon::INFO, words.properties, "Alt+Enter", Act::Properties)),
            item(icon::MORE, words.windows_menu, "", Act::WindowsMenu),
        ]);
        return items;
    }
    let one = if let [row] = rows[..] { folder.entry(row) } else { None };
    let is_folder = one.is_some_and(|e| e.is_dir());
    items.push(item(icon::OPEN, words.open, "Enter", Act::Open));
    if is_folder {
        items.push(item(icon::NEW_TAB, words.open_tab, "", Act::OpenTab));
        items.push(item(icon::TERMINAL, words.terminal, "", Act::Terminal));
    } else if one.is_some() {
        items.push(item(icon::OPEN_WITH, words.open_with, "", Act::OpenWith));
    }
    if !drives {
        items.push(after_line(item(icon::CUT, words.cut, "Ctrl+X", Act::Cut)));
        items.push(item(icon::COPY, words.copy, "Ctrl+C", Act::Copy));
    }
    items.push(item(icon::LINK, words.copy_path, "", Act::CopyPath));
    if !drives {
        if one.is_some() {
            items.push(after_line(item(icon::RENAME, words.rename, "F2", Act::Rename)));
        }
        let mut zip = item(icon::ZIP, words.zip, "", Act::Zip);
        zip.line = one.is_none();
        items.push(zip);
        if one.is_some_and(|e| e.ext() == "zip") {
            items.push(item(icon::ZIP, words.unzip, "", Act::Unzip));
        }
        items.push(item(icon::BIN, words.delete, "Del", Act::Delete));
    }
    items.push(after_line(item(icon::INFO, words.properties, "Alt+Enter", Act::Properties)));
    items.push(item(icon::MORE, words.windows_menu, "", Act::WindowsMenu));
    items
}
