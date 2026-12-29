//! What lies on the desktop, as the shell folder of Windows sees it: files of the user and those for everybody, the Recycle Bin
//! and This PC. Opening, menus and the rest are done by that folder too.
use smooth_platform::util::{hwnd, reg_u32, take};
use std::cell::RefCell;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::SystemServices::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::{ITEMIDLIST, STRRET};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The name of an item within its folder.
pub struct Id(*mut ITEMIDLIST);
impl Id {
    pub fn get(&self) -> *const ITEMIDLIST {
        self.0
    }
}
impl Clone for Id {
    fn clone(&self) -> Id {
        Id(unsafe { ILClone(self.0) })
    }
}
impl Drop for Id {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0 as _)) };
    }
}

pub struct Item {
    pub id: Id,
    /// By which its place is remembered: its path, or the class of something that is no file.
    pub key: String,
    pub name: String,
    pub folder: bool,
    pub link: bool,
    pub hidden: bool,
    pub droppable: bool,
}

pub struct Folder {
    pub shell: IShellFolder,
    /// The desktop itself, with its things that are no files.
    real: bool,
}

/// Windows shows only the Recycle Bin of these unless told otherwise.
const SPECIAL: [(&str, bool); 5] = [
    ("{645FF040-5081-101B-9F08-00AA002F954E}", true),
    ("{20D04FE0-3AEA-1069-A2D8-08002B30309D}", false),
    ("{59031A47-3F72-44A7-89C5-5595FE6B30EE}", false),
    ("{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}", false),
    ("{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}", false),
];
fn wanted(key: &str) -> bool {
    let Some(class) = key.strip_prefix("::") else { return true };
    // Something else that programs put there, or a thing within one of these.
    let Some((class, usual)) = SPECIAL.iter().find(|s| class.eq_ignore_ascii_case(s.0)) else { return false };
    let hide = reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel", class);
    hide.map_or(*usual, |h| h == 0)
}

impl Folder {
    /// The desktop, or any other folder in its place, for tests.
    pub fn open(instead: Option<&std::path::Path>) -> Result<Folder> {
        unsafe {
            let desktop = SHGetDesktopFolder()?;
            let Some(dir) = instead else { return Ok(Folder { shell: desktop, real: true }) };
            let mut id = std::ptr::null_mut();
            SHParseDisplayName(&HSTRING::from(dir.as_os_str()), None::<&IBindCtx>, &mut id, 0, None)?;
            let id = Id(id);
            Ok(Folder { shell: desktop.BindToObject(id.get(), None::<&IBindCtx>)?, real: false })
        }
    }

    fn name(&self, id: *const ITEMIDLIST, how: SHGDNF) -> String {
        unsafe {
            let mut r = STRRET::default();
            let mut s = PWSTR::null();
            if self.shell.GetDisplayNameOf(id, how, &mut r).is_ok() && StrRetToStrW(&mut r, Some(id), &mut s).is_ok() {
                take(s)
            } else {
                String::new()
            }
        }
    }

    pub fn list(&self) -> Vec<Item> {
        let mut out = vec![];
        unsafe {
            let mut all = None;
            let hidden = reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "Hidden") == Some(1);
            let flags = SHCONTF_FOLDERS.0 | SHCONTF_NONFOLDERS.0 | if hidden { SHCONTF_INCLUDEHIDDEN.0 } else { 0 };
            let _ = self.shell.EnumObjects(HWND::default(), flags as u32, &mut all);
            let Some(all) = all else { return out };
            loop {
                let mut one = [std::ptr::null_mut()];
                if all.Next(&mut one, None) != S_OK || one[0].is_null() {
                    break;
                }
                let id = Id(one[0]);
                let key = self.name(id.get(), SHGDN_FORPARSING);
                if key.is_empty() || self.real && !wanted(&key) {
                    continue;
                }
                let mut has = SFGAO_FOLDER.0 | SFGAO_STREAM.0 | SFGAO_LINK.0 | SFGAO_HIDDEN.0 | SFGAO_DROPTARGET.0;
                if self.shell.GetAttributesOf(&[id.get()], &mut has).is_err() {
                    has = 0;
                }
                let is = |f: SFGAO_FLAGS| has & f.0 != 0;
                out.push(Item {
                    name: self.name(id.get(), SHGDN_NORMAL),
                    folder: is(SFGAO_FOLDER) && !is(SFGAO_STREAM),
                    link: is(SFGAO_LINK),
                    hidden: is(SFGAO_HIDDEN),
                    droppable: is(SFGAO_DROPTARGET),
                    key,
                    id,
                });
            }
        }
        // What is no file comes first, then folders, then the rest, by name.
        out.sort_by_cached_key(|i| (!i.key.starts_with("::"), !i.folder, i.name.to_lowercase()));
        out
    }

    pub fn rename(&self, owner: isize, id: &Id, name: &str) -> Result<()> {
        unsafe { self.shell.SetNameOf(Some(hwnd(owner)), id.get(), &HSTRING::from(name), SHGDNF(SHGDN_FOREDITING.0 | SHGDN_INFOLDER.0), None) }
    }
    /// What is written in the field when it is renamed. Without the end that Windows hides.
    pub fn editable(&self, id: &Id) -> String {
        self.name(id.get(), SHGDNF(SHGDN_FOREDITING.0 | SHGDN_INFOLDER.0))
    }
    pub fn may_rename(&self, id: &Id) -> bool {
        let mut has = SFGAO_CANRENAME.0;
        unsafe { self.shell.GetAttributesOf(&[id.get()], &mut has) }.is_ok() && has & SFGAO_CANRENAME.0 != 0
    }

    pub fn object<T: Interface>(&self, owner: isize, ids: &[*const ITEMIDLIST]) -> Result<T> {
        unsafe { self.shell.GetUIObjectOf(hwnd(owner), ids, None) }
    }
    pub fn background<T: Interface>(&self, owner: isize) -> Result<T> {
        unsafe { self.shell.CreateViewObject(hwnd(owner)) }
    }

    /// The menu of these items, or of the empty desktop.
    pub fn menu(&self, owner: isize, ids: &[*const ITEMIDLIST], x: i32, y: i32) -> Result<Picked> {
        let menu: IContextMenu = if ids.is_empty() { self.background(owner)? } else { self.object(owner, ids)? };
        let more = if held(VK_SHIFT) { CMF_EXTENDEDVERBS } else { 0 };
        let popup = Popup::fill(&menu, CMF_CANRENAME | more)?;
        if ids.is_empty() {
            // What Explorer's view adds to the menu of its folder.
            let vi = smooth_core::i18n::language_code() == "vi";
            let (refresh, arrange) = if vi { ("Làm mới", "Sắp xếp biểu tượng") } else { ("Refresh", "Arrange icons") };
            unsafe {
                let _ = InsertMenuW(popup.0, 0, MF_BYPOSITION | MF_STRING, REFRESH, &HSTRING::from(refresh));
                let _ = InsertMenuW(popup.0, 1, MF_BYPOSITION | MF_STRING, ARRANGE, &HSTRING::from(arrange));
                let _ = InsertMenuW(popup.0, 2, MF_BYPOSITION | MF_SEPARATOR, 0, None);
            }
        }
        SHOWN.set(Some(menu.clone()));
        let chosen = unsafe {
            // A menu goes away by itself only if its window has the keyboard.
            let _ = SetForegroundWindow(hwnd(owner));
            TrackPopupMenuEx(popup.0, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, hwnd(owner), None)
        }
        .0 as u32;
        SHOWN.set(None);
        match chosen as usize {
            0 => return Ok(Picked::Nothing),
            REFRESH => return Ok(Picked::Refresh),
            ARRANGE => return Ok(Picked::Arrange),
            _ => {}
        }
        if verb(&menu, chosen - FIRST).eq_ignore_ascii_case("rename") {
            return Ok(Picked::Rename);
        }
        run(&menu, owner, chosen - FIRST, Some((x, y)))?;
        Ok(Picked::Nothing)
    }
    /// Does what the menu would do under this name, such as `copy` or `delete`. Without one: what a double click does.
    pub fn act(&self, owner: isize, ids: &[*const ITEMIDLIST], what: Option<&str>) -> Result<()> {
        let menu: IContextMenu = if ids.is_empty() { self.background(owner)? } else { self.object(owner, ids)? };
        let popup = Popup::fill(&menu, if what.is_none() { CMF_DEFAULTONLY } else { CMF_NORMAL })?;
        unsafe {
            let command = match what {
                None => GetMenuDefaultItem(popup.0, 0, GMDI_USEDISABLED | GMDI_GOINTOPOPUPS),
                Some(v) => (0..GetMenuItemCount(Some(popup.0))).map(|i| GetMenuItemID(popup.0, i)).find(|c| (FIRST..=LAST).contains(c) && verb(&menu, c - FIRST).eq_ignore_ascii_case(v)).unwrap_or(0),
            };
            if (FIRST..=LAST).contains(&command) {
                run(&menu, owner, command - FIRST, None)
            } else {
                Err(E_NOTIMPL.into())
            }
        }
    }
}

const FIRST: u32 = 1;
const LAST: u32 = 0x7fff;
const REFRESH: usize = 0x8001;
const ARRANGE: usize = 0x8002;

/// What the window has to do itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    Nothing,
    Rename,
    Refresh,
    Arrange,
}

struct Popup(HMENU);
impl Popup {
    fn fill(menu: &IContextMenu, flags: u32) -> Result<Popup> {
        unsafe {
            let p = Popup(CreatePopupMenu()?);
            menu.QueryContextMenu(p.0, 0, FIRST, LAST, flags).ok()?;
            Ok(p)
        }
    }
}
impl Drop for Popup {
    fn drop(&mut self) {
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

pub fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

fn verb(menu: &IContextMenu, command: u32) -> String {
    let mut b = [0u16; 128];
    let got = unsafe { menu.GetCommandString(command as usize, GCS_VERBW, None, PSTR(b.as_mut_ptr() as _), b.len() as u32) };
    if got.is_ok() {
        smooth_platform::util::text(&b)
    } else {
        String::new()
    }
}

fn run(menu: &IContextMenu, owner: isize, command: u32, at: Option<(i32, i32)>) -> Result<()> {
    let mut how = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: SEE_MASK_UNICODE,
        hwnd: hwnd(owner),
        // A number in place of a name, as `MAKEINTRESOURCE` does.
        lpVerb: PCSTR(command as usize as *const u8),
        lpVerbW: PCWSTR(command as usize as *const u16),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    if let Some((x, y)) = at {
        how.fMask |= CMIC_MASK_PTINVOKE;
        how.ptInvoke = POINT { x, y };
    }
    if held(VK_SHIFT) {
        how.fMask |= CMIC_MASK_SHIFT_DOWN;
    }
    if held(VK_CONTROL) {
        how.fMask |= CMIC_MASK_CONTROL_DOWN;
    }
    unsafe { menu.InvokeCommand(&how as *const _ as *const CMINVOKECOMMANDINFO) }
}

thread_local! {
    /// The menu on screen, which draws some of its items itself.
    static SHOWN: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}
/// For the window procedure: the messages a shown menu needs.
pub fn forward(m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if !matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    let menu = SHOWN.with_borrow(|s| s.clone())?;
    let mut answer = LRESULT(isize::from(matches!(m, WM_DRAWITEM | WM_MEASUREITEM)));
    unsafe {
        if let Ok(three) = menu.cast::<IContextMenu3>() {
            three.HandleMenuMsg2(m, w, l, Some(&mut answer)).ok()?;
        } else if m != WM_MENUCHAR {
            menu.cast::<IContextMenu2>().ok()?.HandleMenuMsg(m, w, l).ok()?;
        } else {
            return None;
        }
    }
    Some(answer)
}

/// The picture of something by its name, `size` pixels wide, with the colours multiplied by how much is seen. Takes a while.
pub fn picture(key: &str, size: i32) -> Option<windows::Win32::Graphics::Gdi::HBITMAP> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(key), None::<&IBindCtx>).ok()?;
        item.GetImage(SIZE { cx: size, cy: size }, SIIGBF_RESIZETOFIT).or_else(|_| item.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY)).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::*;
    use windows::Win32::System::SystemServices::MK_LBUTTON;

    fn in_apartment(f: impl FnOnce() + Send + 'static) {
        let t = std::thread::spawn(move || unsafe {
            OleInitialize(None).unwrap();
            f();
            OleUninitialize();
        });
        t.join().unwrap();
    }
    fn folder(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("desktop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    /// What a drag does, without a mouse: the shell folder takes a file from another folder of the same drive and moves it.
    #[test]
    fn a_file_dropped_on_the_desktop_moves_there() {
        let (from, to) = (folder("from"), folder("to"));
        std::fs::write(from.join("tệp.txt"), "x").unwrap();
        std::fs::create_dir(to.join("Trong")).unwrap();
        let (a, b) = (from.clone(), to.clone());
        in_apartment(move || {
            let (source, desk) = (Folder::open(Some(&a)).unwrap(), Folder::open(Some(&b)).unwrap());
            let items = source.list();
            assert_eq!(items.len(), 1);
            assert!(!items[0].folder && items[0].key.ends_with("tệp.txt"));
            let there = desk.list();
            assert!(there[0].folder && there[0].droppable, "a folder takes things");
            let data: IDataObject = source.object(0, &[items[0].id.get()]).unwrap();
            let target: IDropTarget = desk.background(0).unwrap();
            let mut effect = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
            unsafe {
                target.DragEnter(&data, MK_LBUTTON, POINTL::default(), &mut effect).unwrap();
                assert_eq!(effect, DROPEFFECT_MOVE);
                effect = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
                target.Drop(&data, MK_LBUTTON, POINTL::default(), &mut effect).unwrap();
            }
        });
        // The shell may do it on a thread of its own.
        let since = std::time::Instant::now();
        while !to.join("tệp.txt").exists() && since.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(to.join("tệp.txt").exists() && !from.join("tệp.txt").exists());
        let _ = (std::fs::remove_dir_all(from), std::fs::remove_dir_all(to));
    }
    #[test]
    fn names_change_and_copies_are_offered() {
        let d = folder("rename");
        std::fs::write(d.join("a.txt"), "x").unwrap();
        let dir = d.clone();
        in_apartment(move || {
            let f = Folder::open(Some(&dir)).unwrap();
            let all = f.list();
            assert!(f.may_rename(&all[0].id));
            // With or without its end, as the user has chosen for all files.
            let name = f.editable(&all[0].id).replacen('a', "b", 1);
            f.rename(0, &all[0].id, &name).unwrap();
            assert!(dir.join("b.txt").exists());
            assert!(picture(&dir.join("b.txt").to_string_lossy(), 48).is_some());
        });
        let _ = std::fs::remove_dir_all(d);
    }
    #[test]
    fn only_what_windows_shows_of_its_own() {
        assert!(wanted(r"C:\a.txt"));
        assert!(!wanted("::{00000000-0000-0000-0000-000000000000}"));
        assert!(!wanted(r"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\C:"));
    }
}
