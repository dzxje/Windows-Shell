//! The context menu Windows itself has for files and folders, and the other things the shell does with them. All of it
//! runs on the window's thread, which has to have an apartment of its own.
use super::util::{hwnd, long_path, text, wide};
use std::cell::RefCell;
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    Nothing,
    /// Windows did it.
    Ran,
    /// The user chose "Rename", which the view has to do itself.
    Rename,
}

/// The same object Explorer would drag or show a menu for. All paths must be in one folder.
fn selection(paths: &[String]) -> Result<IShellItemArray> {
    let folder = |p: &String| Path::new(p).parent().map(|d| d.to_string_lossy().to_lowercase());
    let first = paths.first().ok_or(Error::from(E_INVALIDARG))?;
    if paths.iter().any(|p| folder(p) != folder(first)) {
        return Err(E_INVALIDARG.into());
    }
    unsafe {
        // The shell takes no path with slashes the other way round.
        let ids: Vec<*const ITEMIDLIST> = paths.iter().map(|p| ILCreateFromPathW(PCWSTR(wide(p.replace('/', "\\")).as_ptr())) as *const _).collect();
        let all = if ids.iter().any(|i| i.is_null()) { Err(Error::from(E_FAIL)) } else { SHCreateShellItemArrayFromIDLists(&ids) };
        ids.iter().filter(|i| !i.is_null()).for_each(|i| ILFree(Some(*i)));
        all
    }
}

/// What is dragged for these paths, which must all be in one folder.
pub fn data_object(paths: &[String]) -> Result<IDataObject> {
    unsafe { selection(paths)?.BindToHandler(None, &BHID_DataObject) }
}

fn menu_for_items(paths: &[String]) -> Result<IContextMenu> {
    unsafe { selection(paths)?.BindToHandler(None, &BHID_SFUIObject) }
}
fn menu_for_background(owner: isize, dir: &str) -> Result<IContextMenu> {
    let dir = wide(dir.replace('/', "\\"));
    unsafe {
        let i: IShellItem = SHCreateItemFromParsingName(PCWSTR(dir.as_ptr()), None)?;
        let folder: IShellFolder = i.BindToHandler(None, &BHID_SFObject)?;
        folder.CreateViewObject(hwnd(owner))
    }
}

struct Popup(HMENU);
impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}
/// Commands are numbered from here.
const FIRST: u32 = 1;
const LAST: u32 = 0x7FFF;

fn fill(menu: &IContextMenu, more: u32) -> Result<Popup> {
    unsafe {
        let popup = Popup(CreatePopupMenu()?);
        menu.QueryContextMenu(popup.0, 0, FIRST, LAST, CMF_NORMAL | more).ok()?;
        Ok(popup)
    }
}

thread_local! {
    /// The menu on screen, which draws some of its items itself.
    static SHOWN: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}

/// For the window procedure: the messages a shown menu needs. What it returns is the answer to the message.
pub fn forward(message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if !matches!(message, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    let menu = SHOWN.with(|s| s.borrow().clone())?;
    // The first two answer with TRUE for "done".
    let plain = LRESULT((message == WM_DRAWITEM || message == WM_MEASUREITEM) as isize);
    unsafe {
        if let Ok(m) = menu.cast::<IContextMenu3>() {
            let mut answer = plain;
            m.HandleMenuMsg2(message, wparam, lparam, Some(&mut answer)).ok()?;
            Some(answer)
        } else if message != WM_MENUCHAR {
            menu.cast::<IContextMenu2>().ok()?.HandleMenuMsg(message, wparam, lparam).ok()?;
            Some(plain)
        } else {
            None
        }
    }
}

fn verb(menu: &IContextMenu, command: u32) -> String {
    let mut b = [0u16; 128];
    let got = unsafe { menu.GetCommandString(command as usize, GCS_VERBW, None, PSTR(b.as_mut_ptr() as _), b.len() as u32) };
    if got.is_ok() {
        text(&b)
    } else {
        String::new()
    }
}

fn down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

/// Show the menu at a point of the screen and do what is chosen.
fn show(menu: IContextMenu, owner: isize, dir: Option<&str>, x: i32, y: i32) -> Result<Picked> {
    // Holding Shift shows more, as in Explorer.
    let extended = if down(VK_SHIFT) { CMF_EXTENDEDVERBS } else { 0 };
    let popup = fill(&menu, CMF_CANRENAME | extended)?;
    SHOWN.with(|s| *s.borrow_mut() = Some(menu.clone()));
    let chosen = unsafe { TrackPopupMenuEx(popup.0, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, hwnd(owner), None) }.0 as u32;
    SHOWN.with(|s| *s.borrow_mut() = None);
    if chosen < FIRST {
        return Ok(Picked::Nothing);
    }
    let command = chosen - FIRST;
    if verb(&menu, command).eq_ignore_ascii_case("rename") {
        return Ok(Picked::Rename);
    }
    let dir = dir.map(wide);
    let mut how = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        // `SEE_MASK_UNICODE` is what the headers call `CMIC_MASK_UNICODE`.
        fMask: SEE_MASK_UNICODE | CMIC_MASK_PTINVOKE,
        hwnd: hwnd(owner),
        // A number in place of a name, as `MAKEINTRESOURCE` does.
        lpVerb: PCSTR(command as usize as *const u8),
        lpVerbW: PCWSTR(command as usize as *const u16),
        lpDirectoryW: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ptInvoke: POINT { x, y },
        ..Default::default()
    };
    if down(VK_SHIFT) {
        how.fMask |= CMIC_MASK_SHIFT_DOWN;
    }
    if down(VK_CONTROL) {
        how.fMask |= CMIC_MASK_CONTROL_DOWN;
    }
    unsafe { menu.InvokeCommand(&how as *const _ as *const CMINVOKECOMMANDINFO)? };
    Ok(Picked::Ran)
}

/// The menu for selected items, all in one folder.
pub fn show_for_items(owner: isize, paths: &[String], x: i32, y: i32) -> Result<Picked> {
    show(menu_for_items(paths)?, owner, None, x, y)
}
/// The menu for the empty space of a folder: New, Paste, Properties and what programs add there.
pub fn show_for_background(owner: isize, dir: &str, x: i32, y: i32) -> Result<Picked> {
    show(menu_for_background(owner, dir)?, owner, Some(dir), x, y)
}

/// Open each with the program for it. Whether all did.
pub fn open(owner: isize, paths: &[String]) -> bool {
    paths.iter().fold(true, |all, p| {
        let dir = Path::new(p).parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        let (file, dir) = (wide(p), wide(dir));
        let r = unsafe { ShellExecuteW(Some(hwnd(owner)), PCWSTR::null(), PCWSTR(file.as_ptr()), PCWSTR::null(), PCWSTR(dir.as_ptr()), SW_SHOWNORMAL) };
        r.0 as isize > 32 && all
    })
}

/// Windows' own "Open with" box.
pub fn open_with(owner: isize, path: &str) -> bool {
    let file = wide(path);
    let info = OPENASINFO { pcszFile: PCWSTR(file.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_EXEC | OAIF_ALLOW_REGISTRATION };
    unsafe { SHOpenWithDialog(Some(hwnd(owner)), &info) }.is_ok()
}

/// Windows' own properties box.
pub fn properties(owner: isize, paths: &[String]) -> bool {
    match paths {
        [] => false,
        [one] => unsafe { SHObjectProperties(Some(hwnd(owner)), SHOP_FILEPATH, PCWSTR(wide(one).as_ptr()), PCWSTR::null()).as_bool() },
        many => {
            let data = selection(many).and_then(|a| unsafe { a.BindToHandler::<_, IDataObject>(None, &BHID_DataObject) });
            data.and_then(|d| unsafe { SHMultiFileProperties(&d, 0) }).is_ok()
        }
    }
}

/// A terminal that starts in this folder: Windows Terminal, else PowerShell.
pub fn terminal_here(dir: &str) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows::Win32::System::Threading::CREATE_NEW_CONSOLE;
    if !Path::new(&long_path(dir)).is_dir() {
        return false;
    }
    // The folder is passed as the current one, which needs no quoting.
    if Command::new("wt.exe").args(["-d", "."]).current_dir(dir).spawn().is_ok() {
        return true;
    }
    let Some(root) = std::env::var_os("SystemRoot") else { return false };
    let shell = Path::new(&root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    Command::new(shell).current_dir(dir).creation_flags(CREATE_NEW_CONSOLE.0).spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::util::{worker, Com, Temp};

    #[test]
    fn windows_has_a_menu_for_files_and_for_the_folder() {
        let t = Temp::new("menu");
        let files = vec![t.file("a.txt", "a"), t.file("b.txt", "b")];
        let root = t.root();
        // Nothing is shown and nothing chosen: the menus are only filled.
        worker("test", Com::Apartment, move || {
            let items = menu_for_items(&files).unwrap();
            let popup = fill(&items, CMF_CANRENAME).unwrap();
            let count = unsafe { GetMenuItemCount(Some(popup.0)) };
            assert!(count > 3, "{count}");
            let verbs: Vec<String> = (0..count).map(|i| unsafe { GetMenuItemID(popup.0, i) }).filter(|id| (FIRST..=LAST).contains(id)).map(|id| verb(&items, id - FIRST)).collect();
            assert!(verbs.iter().any(|v| v.eq_ignore_ascii_case("copy")), "{verbs:?}");
            let back = menu_for_background(0, &root).unwrap();
            assert!(unsafe { GetMenuItemCount(Some(fill(&back, 0).unwrap().0)) } > 0);
        })
        .unwrap()
        .join()
        .unwrap();
    }
    #[test]
    fn one_menu_is_for_one_folder() {
        assert!(selection(&[]).is_err());
        assert!(selection(&[r"C:\a\x".into(), r"C:\b\y".into()]).is_err());
        assert_eq!(forward(WM_DRAWITEM, WPARAM(0), LPARAM(0)), None);
        assert!(!terminal_here(r"C:\no\such\folder\at\all") && !properties(0, &[]));
    }
}
