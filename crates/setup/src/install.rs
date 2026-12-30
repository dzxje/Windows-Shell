//! Installing, updating and removing. Everything belongs to the current user.
use crate::running;
use setup::{aside, inside, program_of, Installed, Options, Was, APP, EARLIER, LINKS, LIST, SETUP};
use smooth_platform::{apps, one, own, util};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use takeover::{Part, Status};
use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

const ENTRY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\WindowsShell";
/// The shell when installed on its own: the name it has in the registry and as a folder, and its file. Up to 0.6.0-vi.6 it was called Smooth.
const SHELLS: [(&str, &str); 2] = [("Barely", "barely.exe"), ("Smooth", "smooth.exe")];
/// The class of the window by which a running taskbar is found, whatever its file is called.
const BAR: &str = "SmoothShellHost";
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// What to say at the end, and the exit code.
pub struct Done {
    pub text: String,
    pub code: i32,
    /// To be started when everything has been said: it deletes the program that is speaking.
    pub after: Option<Command>,
}

/// The sentences, in Vietnamese or English.
#[derive(Clone, Copy)]
struct Words(bool);
impl Words {
    fn say(self, vi: &str, en: &str) -> String {
        if self.0 { vi } else { en }.to_string()
    }
}

fn var(name: &str) -> Result<PathBuf, String> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from).ok_or_else(|| format!("{name} is not set"))
}
fn folder() -> Result<PathBuf, String> {
    Ok(var("LOCALAPPDATA")?.join(r"Programs\WindowsShell"))
}
fn start_menu() -> Result<PathBuf, String> {
    Ok(var("APPDATA")?.join(r"Microsoft\Windows\Start Menu\Programs"))
}
fn at(path: &Path, e: impl std::fmt::Display) -> String {
    format!("{}: {e}", path.display())
}

/// The taskbar installed on its own, from before it was part of the one program.
struct Alone {
    /// Its name in the registry, and that of its shortcut.
    name: &'static str,
    exe: PathBuf,
    /// Made here, so the one program takes its place. The original Smooth is left alone.
    ours: bool,
}
impl Alone {
    fn dir(&self) -> &Path {
        self.exe.parent().unwrap_or(&self.exe)
    }
}

fn alone(dir: &Path) -> Vec<Alone> {
    let mut found: Vec<Alone> = Vec::new();
    for (name, exe) in SHELLS {
        let entry = format!(r"{UNINSTALL}\{name}");
        let said = util::reg_text(HKEY_CURRENT_USER, &entry, "InstallLocation").filter(|p| !p.is_empty()).map(PathBuf::from);
        let usual = var("LOCALAPPDATA").ok().map(|l| l.join("Programs").join(name));
        // Only copies made here have `vi` in their version.
        let ours = name == "Barely" || util::reg_text(HKEY_CURRENT_USER, &entry, "DisplayVersion").is_some_and(|v| v.contains("-vi."));
        for exe in [said, usual].into_iter().flatten().map(|d| d.join(exe)) {
            if exe.is_file() && !inside(&exe.to_string_lossy(), &dir.to_string_lossy()) && !found.iter().any(|f| same(&f.exe, &exe)) {
                found.push(Alone { name, exe, ours });
            }
        }
    }
    found
}

/// Whether Windows starts something of this name for the user, from one of these folders.
fn starts(name: &str, folders: &[&Path]) -> bool {
    let off = util::reg_bytes(HKEY_CURRENT_USER, APPROVED, name).is_some_and(|b| b.first().is_some_and(|b| b & 1 != 0));
    !off && util::reg_text(HKEY_CURRENT_USER, RUN, name).is_some_and(|c| folders.iter().any(|f| inside(program_of(&c), &f.to_string_lossy())))
}
fn forget_start(name: &str) {
    util::reg_delete(HKEY_CURRENT_USER, RUN, name);
    util::reg_delete(HKEY_CURRENT_USER, APPROVED, name);
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Where a shortcut leads, if it can be read.
fn target(link: &Path) -> Option<String> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(link.as_os_str()), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        Some(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]))
    }
}
/// Removes a shortcut of ours. One that has been made to lead elsewhere is somebody else's now.
fn remove_link(link: &Path, ours: &Path) -> Result<(), String> {
    if link.is_file() && target(link).is_some_and(|t| inside(&t, &ours.to_string_lossy())) {
        std::fs::remove_file(link).map_err(|e| at(link, e))?;
    }
    Ok(())
}

fn read_list(dir: &Path) -> Result<Installed, String> {
    match std::fs::read_to_string(dir.join(LIST)) {
        Ok(t) => Ok(Installed::parse(&t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Installed::default()),
        Err(e) => Err(at(&dir.join(LIST), e)),
    }
}
fn write_list(dir: &Path, list: &Installed) -> Result<(), String> {
    let (tmp, file) = (dir.join("installed.tmp"), dir.join(LIST));
    std::fs::write(&tmp, list.text()).and_then(|()| std::fs::rename(&tmp, &file)).map_err(|e| at(&file, e))
}

/// Puts a new file in place of an old one, which may be running: a running program cannot be overwritten, but renamed.
/// The old one stays beside it until `settle`.
fn replace(from: &Path, to: &Path) -> Result<(), String> {
    let [old, new] = [to.with_extension("old.exe"), to.with_extension("new.exe")];
    // The contents alone. A copy would also carry the note that the file came from the internet, which was for the installer.
    std::fs::read(from).and_then(|b| std::fs::write(&new, b)).map_err(|e| at(&new, e))?;
    let had = to.exists();
    if had {
        let _ = std::fs::remove_file(&old);
        std::fs::rename(to, &old).map_err(|e| at(to, e))?;
    }
    if let Err(e) = std::fs::rename(&new, to) {
        if had {
            let _ = std::fs::rename(&old, to);
        }
        return Err(at(to, e));
    }
    Ok(())
}
/// Fails while the old one still runs; the next update or the removal takes it.
fn settle(to: &Path) {
    let _ = std::fs::remove_file(to.with_extension("old.exe"));
}
/// The old one again, or nothing where nothing was. The new one is moved out of the way, since it cannot be deleted while it runs.
fn unreplace(to: &Path) -> bool {
    let [old, new] = [to.with_extension("old.exe"), to.with_extension("new.exe")];
    let _ = std::fs::remove_file(&new);
    if to.exists() && std::fs::rename(to, &new).is_err() {
        return false;
    }
    let back = !old.exists() || std::fs::rename(&old, to).is_ok();
    let _ = std::fs::remove_file(&new);
    back
}

fn register(dir: &Path, list: &Installed) -> Result<(), String> {
    let setup = dir.join(SETUP).to_string_lossy().into_owned();
    let icon = dir.join(APP);
    let size: u64 = list.files.iter().filter_map(|n| dir.join(n).metadata().ok()).map(|m| m.len() / 1024).sum();
    let text = [
        ("DisplayName", "Windows Shell".to_string()),
        ("DisplayVersion", env!("CARGO_PKG_VERSION").to_string()),
        ("Publisher", "dzxje".to_string()),
        ("DisplayIcon", icon.to_string_lossy().into_owned()),
        ("InstallLocation", dir.to_string_lossy().into_owned()),
        ("UninstallString", format!("\"{setup}\" --uninstall")),
        ("QuietUninstallString", format!("\"{setup}\" --uninstall --quiet")),
    ];
    for (name, value) in text {
        util::reg_set_text(HKEY_CURRENT_USER, ENTRY, name, &value).map_err(|e| e.message())?;
    }
    for (name, value) in [("EstimatedSize", size as u32), ("NoModify", 1), ("NoRepair", 1)] {
        util::reg_set_u32(HKEY_CURRENT_USER, ENTRY, name, value).map_err(|e| e.message())?;
    }
    Ok(())
}

/// Everything that runs or starts by itself, in the earlier form or in this one.
struct Before {
    alone: Vec<Alone>,
    /// The programs that show the taskbar and the round buttons.
    bar: Option<PathBuf>,
    buttons: Option<PathBuf>,
    starts: Was,
}
impl Before {
    fn look(dir: &Path, source: &Path) -> Before {
        let alone: Vec<Alone> = alone(dir);
        let folders: Vec<&Path> = alone.iter().filter(|a| a.ours).map(Alone::dir).chain([dir]).collect();
        // One tried out from beside this installer counts too.
        let runs = |class: &str| running::host(class).filter(|p| folders.iter().chain([&source]).any(|f| inside(&p.path, &f.to_string_lossy()))).map(|p| PathBuf::from(p.path));
        let (bar, buttons) = (runs(BAR), runs(buttons::HOST));
        let only_buttons = util::reg_text(HKEY_CURRENT_USER, RUN, one::RUN).is_some_and(|c| c.trim_end().ends_with("--buttons"));
        let now = starts(one::RUN, &folders);
        let starts = Was { bar: now && !only_buttons || SHELLS.iter().any(|s| starts(s.0, &folders)), buttons: now && only_buttons || starts(buttons::RUN_NAME, &folders) };
        Before { alone, bar, buttons, starts }
    }
    fn running(&self) -> Was {
        Was { bar: self.bar.is_some(), buttons: self.buttons.is_some() }
    }
    fn ours(&self) -> impl Iterator<Item = &Alone> {
        self.alone.iter().filter(|a| a.ours)
    }
    /// Starts again exactly what ran before. Each of them sees to it that there is only one of it.
    fn bring_back(&self) {
        let start = |exe: &Path, options: &[&str]| drop(Command::new(exe).args(options).current_dir(std::env::temp_dir()).spawn());
        if let Some(exe) = &self.bar {
            start(exe, &[]);
        }
        if let Some(exe) = self.buttons.as_ref().filter(|b| self.bar.as_ref() != Some(*b)) {
            let one = exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case(APP));
            start(exe, if one { &["--buttons"] } else { &[] });
        }
    }
}

pub fn install(o: &Options, vi: bool) -> Result<Done, String> {
    let w = Words(vi);
    let dir = folder()?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let source = me.parent().ok_or("no folder")?.to_path_buf();
    // Run from the installed copy there is nothing to copy.
    let in_place = inside(&me.to_string_lossy(), &dir.to_string_lossy());
    if !source.join(APP).is_file() {
        return Err(w.say(
            &format!("Không thấy {APP} bên cạnh setup.exe. Hãy giải nén toàn bộ tệp zip rồi chạy lại."),
            &format!("There is no {APP} beside setup.exe. Extract the whole zip file and run it again."),
        ));
    }
    std::fs::create_dir_all(&dir).map_err(|e| at(&dir, e))?;
    let before = Before::look(&dir, &source);
    let app = dir.join(APP);
    let mut list = read_list(&dir)?;
    // Only shortcuts and the entry are to be set right if nothing is copied and nothing earlier is there.
    let moving = !in_place || before.ours().next().is_some() || EARLIER.iter().any(|e| list.files.contains(*e));

    if !in_place {
        for exe in [APP, SETUP] {
            // An earlier update may have left a program running from the file it was renamed to. Better to stop here than half way.
            let old = dir.join(&aside(exe)[0]);
            if old.exists() && std::fs::remove_file(&old).is_err() {
                return Err(w.say(
                    &format!("Một bản {exe} cũ vẫn đang chạy. Hãy đóng nó hoặc khởi động lại máy rồi cài lại. Chưa có gì bị thay đổi."),
                    &format!("An older {exe} is still running. Close it or restart the computer, then install again. Nothing has been changed."),
                ));
            }
        }
    }
    // A taskbar that is none of ours: two would be in each other's way. One that only lies there matters if ours was not in use.
    let other = running::host(BAR).map(|p| PathBuf::from(p.path)).filter(|p| before.bar.as_ref() != Some(p));
    let unused = !before.running().bar && !before.starts.bar;
    let other = other.or_else(|| before.alone.iter().find(|a| !a.ours && unused).map(|a| a.exe.clone()));
    let running = Was { bar: before.running().bar && other.is_none(), ..before.running() };

    if moving {
        if let Err(e) = put(&source, &dir, &before, &mut list, in_place, w) {
            before.bring_back();
            return Err(e);
        }
        let start = if o.quiet || in_place || other.is_some() { running } else { Was { bar: true, ..running } };
        if let Err(why) = try_out(&app, &before, start) {
            running::close(&dir, &[APP.to_string()]);
            let back = in_place || [&app, &dir.join(SETUP)].map(|f| unreplace(f)) == [true, true];
            before.bring_back();
            let mut text = w.say(&format!("Bản mới không chạy được{why}."), &format!("The new version does not start{why}."));
            text += &if back {
                w.say(" Bản cũ đã được đặt lại.", " The earlier one is back in its place.")
            } else {
                w.say(
                    &format!(" Không đặt lại được bản cũ trong {}. Hãy khởi động lại máy rồi cài lại.", dir.display()),
                    &format!(" The earlier one in {} could not be put back. Restart the computer and install again.", dir.display()),
                )
            };
            return Err(text);
        }
    }

    // It runs, so everything may lead to it now, and after that what was there before can go.
    let mut notes = Vec::new();
    if let Some(path) = &other {
        let path = path.display();
        notes.push(w.say(
            &format!("Một thanh tác vụ khác đã có ở {path}: giữ nguyên bản đó và không bật thanh tác vụ của Windows Shell. Muốn đổi, hãy gỡ hoặc thoát nó rồi mở Windows Shell."),
            &format!("Another taskbar is already at {path}: it is left alone, and that of Windows Shell is not switched on. To change over, remove or quit it and open Windows Shell."),
        ));
    }
    point_folders(&dir, &app, o.default_files)
        .map_err(|e| w.say(&format!("Đã cài xong, nhưng không đặt được Tệp để mở thư mục: {e}"), &format!("Installed, but folders could not be set to open with Files: {e}")))?;
    if moving {
        clear_away(&dir, &app, &before, &mut list)?;
    }
    put_links(&dir, &mut list, vi, w, &mut notes)?;
    register(&dir, &list)?;

    let mut text = w.say(&format!("Đã cài Windows Shell vào {}.", dir.display()), &format!("Windows Shell is installed in {}.", dir.display()));
    for n in notes {
        text += "\n\n";
        text += &n;
    }
    Ok(Done { text, code: 0, after: None })
}

/// Closes what runs and puts the new files there. Whatever fails here, the earlier programs are all still in their places.
fn put(source: &Path, dir: &Path, before: &Before, list: &mut Installed, in_place: bool, w: Words) -> Result<(), String> {
    let busy = |p: &running::Process| {
        let path = &p.path;
        Err(w.say(
            &format!("{path} vẫn đang chạy, có thể vì đang sao chép tệp. Hãy chờ xong hoặc đóng nó rồi cài lại. Chưa có gì bị thay đổi."),
            &format!("{path} is still running, perhaps because it is copying files. Wait for it or close it, then install again. Nothing has been changed."),
        ))
    };
    // The copy tried out from beside this installer makes room for the installed one. Any other would be handed what is started here.
    let still = running::close(source, &[APP.to_string()]);
    let elsewhere = running::all().into_iter().filter(|p| p.name().eq_ignore_ascii_case(APP) && !inside(&p.path, &dir.to_string_lossy()));
    if let Some(p) = still.into_iter().chain(elsewhere).next() {
        return busy(&p);
    }
    // Windows of the earlier programs that will not close keep running from their files, which the next update takes away.
    let still = running::close(dir, &[APP].iter().chain(&EARLIER).map(|n| n.to_string()).collect::<Vec<_>>());
    if let Some(p) = still.iter().find(|p| setup::QUIET.contains(&p.name().as_str())) {
        return busy(p);
    }
    for a in before.ours() {
        let name = a.exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(p) = running::close(a.dir(), &[name]).first() {
            return busy(p);
        }
    }
    if in_place {
        return Ok(());
    }
    // The list first: whatever is interrupted after this can still be removed.
    list.files.extend([APP, SETUP].map(String::from));
    write_list(dir, list)?;
    replace(&source.join(APP), &dir.join(APP))?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    replace(&me, &dir.join(SETUP)).inspect_err(|_| {
        unreplace(&dir.join(APP));
    })
}

/// Starts the new program as what ran before, or at least sees that it can run. The error is what to add in brackets, if anything.
fn try_out(app: &Path, before: &Before, start: Was) -> Result<(), String> {
    // Before the entry goes, which counts for the switch as long as there is no other word on it.
    if before.buttons.is_some() || before.starts.buttons {
        buttons::want(true).map_err(|e| format!(" (buttons.txt: {e})"))?;
    }
    let fine = match start.options() {
        Some(options) => running::comes(app, options, if start.bar { BAR } else { buttons::HOST }),
        None => running::ask(app, &["--version"], Duration::from_secs(20)),
    };
    if fine {
        Ok(())
    } else {
        Err(String::new())
    }
}

/// Moves over what starts with Windows and the status line of Claude Code, then removes the earlier programs.
fn clear_away(dir: &Path, app: &Path, before: &Before, list: &mut Installed) -> Result<(), String> {
    for old in before.ours().map(|a| a.exe.clone()).chain([dir.join("barely.exe")]).filter(|p| p.is_file()) {
        running::ask(app, &["--adopt", &old.to_string_lossy()], Duration::from_secs(15));
    }
    let folders: Vec<&Path> = before.ours().map(Alone::dir).chain([dir]).collect();
    let earlier = || SHELLS.iter().map(|s| s.0).chain([buttons::RUN_NAME]);
    if earlier().any(|n| starts(n, &folders)) {
        if let Some(command) = before.starts.command(&app.to_string_lossy()) {
            forget_start(one::RUN);
            util::reg_set_text(HKEY_CURRENT_USER, RUN, one::RUN, &command).map_err(|e| e.message())?;
        }
    }
    for name in earlier() {
        // Also one that is switched off. One of somebody else's stays.
        if util::reg_text(HKEY_CURRENT_USER, RUN, name).is_some_and(|c| folders.iter().any(|f| inside(program_of(&c), &f.to_string_lossy()))) {
            forget_start(name);
        }
    }
    for exe in EARLIER.into_iter().filter(|e| list.files.contains(*e)).collect::<Vec<_>>() {
        let left = [exe.to_string()].into_iter().chain(aside(exe)).filter(|n| std::fs::remove_file(dir.join(n)).is_err() && dir.join(n).exists()).count();
        if left == 0 {
            list.files.remove(exe);
        }
    }
    let menu = start_menu()?;
    for a in before.ours() {
        // One from before the new name has got a shortcut with the new one.
        for name in [a.name, "Barely"] {
            remove_link(&menu.join(format!("{name}.lnk")), a.dir())?;
        }
        let gone = [a.exe.clone(), a.exe.with_extension("old.exe"), a.exe.with_extension("new.exe")].iter().all(|f| std::fs::remove_file(f).is_ok() || !f.exists());
        if gone {
            util::reg_delete_tree(HKEY_CURRENT_USER, &format!(r"{UNINSTALL}\{}", a.name));
            // Fails when others have put something there, which then stays.
            let _ = std::fs::remove_dir(a.dir());
        }
    }
    settle(app);
    settle(&dir.join(SETUP));
    write_list(dir, list)
}

/// Folders and Win+E that open with the earlier `files.exe` open with the one program from now on, and all of them if that is asked for.
fn point_folders(dir: &Path, app: &Path, all: bool) -> Result<(), takeover::Error> {
    let (old, app) = (dir.join("files.exe").to_string_lossy().into_owned(), app.to_string_lossy());
    for part in Part::ALL {
        if all || takeover::state(part, &old)? == Status::On {
            takeover::make_default(part, &app)?;
        } else if takeover::leads_here(part, &old)? {
            // The rest of it is somebody else's by now. What still names the program that goes away is put back as it was.
            takeover::undo_default(part)?;
        }
    }
    Ok(())
}

fn put_links(dir: &Path, list: &mut Installed, vi: bool, w: Words, notes: &mut Vec<String>) -> Result<(), String> {
    let menu = start_menu()?;
    let app = dir.join(APP).to_string_lossy().into_owned();
    let kinds = [one::Kind::Files, one::Kind::Tasks, one::Kind::Settings].map(|k| (k.flag(), k.icon(), k.id()));
    let wanted: Vec<_> = LINKS.iter().map(|l| format!("{}.lnk", l[usize::from(!vi)])).zip([("", 1, "WindowsShell")].into_iter().chain(kinds)).collect();
    // Shortcuts of ours that are no longer wanted: an earlier name, or another language.
    for name in list.links.clone() {
        if !wanted.iter().any(|l| l.0 == name) {
            remove_link(&menu.join(&name), dir)?;
            list.links.remove(&name);
        }
    }
    for (name, (options, icon, id)) in &wanted {
        let link = menu.join(name);
        if link.exists() && !target(&link).is_some_and(|t| inside(&t, &dir.to_string_lossy())) {
            notes.push(w.say(&format!("Đã có lối tắt khác tên {name} nên giữ nguyên."), &format!("There is already another shortcut called {name}; it is left as it is.")));
            continue;
        }
        list.links.insert(name.clone());
        write_list(dir, list)?;
        apps::write_link_as(&link, &app, options, "Windows Shell", *icon, id).map_err(|e| at(&link, e.message()))?;
    }
    write_list(dir, list)
}

/// Switches the takeover off and says what was left.
pub fn restore(vi: bool) -> Result<Done, String> {
    let w = Words(vi);
    // First of all: without a desktop the rest is of no use.
    let shell = own::is_on();
    if shell {
        own::give_back(Duration::from_secs(30));
    }
    let report = takeover::undo_all().map_err(|e| w.say(&format!("Không khôi phục được cách mở thư mục: {e}"), &format!("The way folders open could not be restored: {e}")))?;
    if !report.left.is_empty() {
        let keys = report.left.join("\n");
        return Ok(Done {
            text: w.say(
                &format!("Đã khôi phục. Những khoá sau đã bị chương trình khác sửa nên giữ nguyên:\n{keys}"),
                &format!("Restored. These keys have been changed by someone else since and are left as they are:\n{keys}"),
            ),
            code: 2,
            after: None,
        });
    }
    let text = if shell {
        w.say("Explorer lại là màn hình nền, chậm nhất từ lần đăng nhập sau.", "Explorer is the desktop again, at the latest from the next time you sign in.")
    } else if report.changed {
        w.say("Thư mục lại mở như trước.", "Folders open as before.")
    } else {
        w.say("Không có gì cần khôi phục.", "There was nothing to restore.")
    };
    Ok(Done { text, code: 0, after: None })
}

/// Settings only, each file by name. What the person wrote themselves, such as notes and lists, stays.
fn forget_settings(shell_too: bool) -> Result<(), String> {
    let [data, barely] = ["Smooth", "Barely"].map(|n| var("LOCALAPPDATA").map(|l| l.join(n)));
    let (data, barely) = (data?, barely?);
    let mut files = vec![data.join(r"Files\config.txt"), data.join(r"Files\window.txt"), data.join(r"Files\crash.txt")];
    if shell_too {
        // One that began under the earlier name keeps its settings in that folder.
        for d in [&data, &barely] {
            files.extend(["config.toml", "config.broken.toml", "screen.json", "update.json", "crash.txt"].map(|f| d.join(f)));
        }
    }
    // The first two are from when each program had a language of its own.
    let ours = var("LOCALAPPDATA")?.join("WindowsShell");
    files.extend(["tasks-language.txt", "settings-language.txt", "buttons.txt", buttons::SKIP_FILE].map(|f| ours.join(f)));
    for f in files {
        match std::fs::remove_file(&f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(at(&f, e)),
            _ => {}
        }
    }
    // Only if nothing else is in them.
    let _ = std::fs::remove_dir(data.join("Files"));
    let _ = std::fs::remove_dir(data);
    if shell_too {
        let _ = std::fs::remove_dir(barely);
    }
    Ok(())
}

pub fn uninstall(o: &Options, vi: bool) -> Result<Done, String> {
    let w = Words(vi);
    let dir = folder()?;
    let shell = own::is_on();
    // Folders must not be left pointing at a program that is about to go.
    let restored = restore(vi)?;
    let list = read_list(&dir)?;
    let mut names: Vec<String> = list.files.iter().filter(|n| *n != SETUP).cloned().collect();
    let aside_names: Vec<String> = names.iter().flat_map(|n| aside(n)).collect();
    names.extend(aside_names);
    if list.files.contains(SETUP) {
        names.push(SETUP.to_string());
        names.extend(aside(SETUP));
    }
    let still = running::close(&dir, &names);
    // Nobody is left without a desktop, however this goes on.
    if shell && !own::give_back(Duration::from_secs(30)) {
        return Err(w.say(
            "Không mở lại được Explorer, nên chưa gỡ gì. Hãy nhấn Ctrl+Shift+Esc, chọn chạy tác vụ mới và gõ explorer.exe, rồi gỡ lại.",
            "Explorer does not start, so nothing has been removed. Press Ctrl+Shift+Esc, run a new task, type explorer.exe, and uninstall again.",
        ));
    }
    if let Some(p) = still.first() {
        let name = p.name();
        return Err(w.say(&format!("{name} vẫn đang chạy. Hãy đóng nó rồi gỡ lại."), &format!("{name} is still running. Close it and uninstall again.")));
    }
    // Gives Claude Code its own status line back.
    if dir.join(APP).is_file() {
        running::ask(&dir.join(APP), &["--let-go"], Duration::from_secs(15));
    }
    for name in SHELLS.iter().map(|s| s.0).chain([buttons::RUN_NAME, one::RUN]) {
        if util::reg_text(HKEY_CURRENT_USER, RUN, name).is_some_and(|c| inside(program_of(&c), &dir.to_string_lossy())) {
            forget_start(name);
        }
    }
    let menu = start_menu()?;
    for name in &list.links {
        remove_link(&menu.join(name), &dir)?;
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let in_place = inside(&me.to_string_lossy(), &dir.to_string_lossy());
    for name in &names {
        let file = dir.join(name);
        // A running program cannot delete itself.
        if in_place && name == SETUP {
            continue;
        }
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(at(&file, e)),
            _ => {}
        }
    }
    let _ = std::fs::remove_file(dir.join("installed.tmp"));
    let _ = std::fs::remove_file(dir.join(LIST));
    util::reg_delete_tree(HKEY_CURRENT_USER, ENTRY);
    if o.forget_settings {
        forget_settings(alone(&dir).is_empty())?;
    }
    if let Ok(data) = takeover::data_dir() {
        let _ = std::fs::remove_file(data.join("handback.txt"));
        let _ = std::fs::remove_dir(data);
    }
    let after = if in_place {
        // A moment after we have ended: this one file, and its folder if nothing else is in it.
        let line = format!("/C ping -n 4 127.0.0.1 >nul & del /q \"{}\" & rmdir \"{}\"", dir.join(SETUP).display(), dir.display());
        let mut cmd = Command::new(var("SystemRoot")?.join(r"System32\cmd.exe"));
        cmd.raw_arg(line).current_dir(std::env::temp_dir()).creation_flags(CREATE_NO_WINDOW.0);
        Some(cmd)
    } else {
        // Fails when others have put something there, which then stays.
        let _ = std::fs::remove_dir(&dir);
        None
    };
    let mut text = w.say("Đã gỡ Windows Shell.", "Windows Shell has been removed.");
    if restored.code != 0 {
        text = format!("{text}\n\n{}", restored.text);
    }
    Ok(Done { text, code: 0, after })
}
