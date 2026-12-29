//! Installing, updating and removing. Everything belongs to the current user.
use crate::running;
use setup::{aside, inside, program_of, Installed, Options, Program, LIST, PROGRAMS, SETUP};
use smooth_platform::{apps, util};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

const ENTRY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\WindowsShell";
/// The shell when installed on its own: the name it has in the registry and as a folder, and its file. Up to 0.6.0-vi.6 it was called Smooth.
const SHELLS: [(&str, &str); 2] = [("Barely", SHELL), ("Smooth", "smooth.exe")];
const SHELL: &str = "barely.exe";
const BUTTONS: &str = "buttons.exe";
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

/// A separate installation of the shell, or a copy of it running from elsewhere: where it is. The one lying beside this
/// installer is not another, it is the one to install.
fn other_shell(ours: &Path, beside: Option<&Path>) -> Option<String> {
    let dir = ours.to_string_lossy();
    let mut found: Vec<String> = Vec::new();
    for (name, exe) in SHELLS {
        if let Some(place) = util::reg_text(HKEY_CURRENT_USER, &format!(r"{UNINSTALL}\{name}"), "InstallLocation").filter(|p| !p.is_empty()) {
            found.push(Path::new(&place).join(exe).to_string_lossy().into_owned());
        }
        if let Ok(local) = var("LOCALAPPDATA") {
            found.push(local.join("Programs").join(name).join(exe).to_string_lossy().into_owned());
        }
        if let Some(command) = util::reg_text(HKEY_CURRENT_USER, RUN, name) {
            found.push(program_of(&command).to_string());
        }
    }
    found.retain(|p| Path::new(p).is_file());
    found.extend(running::all().into_iter().filter(|p| SHELLS.iter().any(|s| s.1 == p.name())).map(|p| p.path));
    found.into_iter().find(|p| !inside(p, &dir) && !beside.is_some_and(|b| same(Path::new(p), &b.join(SHELL))))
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
    // Fails while the old one still runs; the next update or the removal takes it.
    let _ = std::fs::remove_file(&old);
    Ok(())
}

fn register(dir: &Path, list: &Installed) -> Result<(), String> {
    let setup = dir.join(SETUP).to_string_lossy().into_owned();
    let icon = ["files.exe", SHELL].iter().map(|n| dir.join(n)).find(|p| p.is_file()).unwrap_or_else(|| dir.join(SETUP));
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

pub fn install(o: &Options, vi: bool) -> Result<Done, String> {
    let dir = folder()?;
    let runs = || running::within(&dir).iter().any(|p| p.name() == BUTTONS);
    let had_buttons = runs();
    let mut done = put(o, vi);
    // Whatever became of the rest: they were on, and are to be on.
    if had_buttons && !runs() {
        if let Err(e) = Command::new(dir.join(BUTTONS)).current_dir(std::env::temp_dir()).spawn() {
            if let Ok(d) = &mut done {
                d.text += &format!("\n\n{}", at(&dir.join(BUTTONS), e));
            }
        }
    }
    done
}

fn put(o: &Options, vi: bool) -> Result<Done, String> {
    let w = Words(vi);
    let dir = folder()?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let source = me.parent().ok_or("no folder")?.to_path_buf();
    // Run from the installed copy there is nothing to copy, only shortcuts and the entry to set right.
    let in_place = inside(&me.to_string_lossy(), &dir.to_string_lossy());
    let other = other_shell(&dir, (!in_place).then_some(source.as_path()));
    let payload: Vec<&Program> = PROGRAMS.iter().filter(|p| !in_place && source.join(p.exe).is_file() && !(p.exe == SHELL && other.is_some())).collect();
    if !in_place && !PROGRAMS.iter().any(|p| source.join(p.exe).is_file()) {
        return Err(
            w.say("Không thấy chương trình nào bên cạnh setup.exe. Hãy giải nén toàn bộ tệp zip rồi chạy lại.", "There is no program beside setup.exe. Extract the whole zip file and run it again.")
        );
    }
    std::fs::create_dir_all(&dir).map_err(|e| at(&dir, e))?;

    let names: Vec<String> = payload.iter().map(|p| p.exe.to_string()).collect();
    let was_running = running::within(&dir).iter().any(|p| p.name() == SHELL) && names.iter().any(|n| n == SHELL);
    // Those that will not close keep running from the renamed file.
    running::close(&dir, &names);

    if !in_place {
        // An earlier update may have left a program running from the file it was renamed to. Better to stop here than half way.
        for exe in names.iter().map(String::as_str).chain([SETUP]) {
            let old = dir.join(&aside(exe)[0]);
            if old.exists() && std::fs::remove_file(&old).is_err() {
                return Err(w.say(
                    &format!("Một bản {exe} cũ vẫn đang chạy. Hãy đóng nó hoặc khởi động lại máy rồi cài lại. Chưa có gì bị thay đổi."),
                    &format!("An older {exe} is still running. Close it or restart the computer, then install again. Nothing has been changed."),
                ));
            }
        }
        // The copy tried out from beside this installer makes room for the installed one.
        if names.iter().any(|n| n == SHELL) {
            running::close(&source, &[SHELL.to_string()]);
        }
    }

    // The list first: whatever is interrupted after this can still be removed.
    let mut list = read_list(&dir)?;
    if !in_place {
        list.files.extend(names.iter().cloned());
        list.files.insert(SETUP.to_string());
    }
    write_list(&dir, &list)?;
    if !in_place {
        for p in &payload {
            replace(&source.join(p.exe), &dir.join(p.exe))?;
        }
        replace(&me, &dir.join(SETUP))?;
    }

    let menu = start_menu()?;
    let mut links = Vec::new();
    for p in PROGRAMS.iter().filter(|p| p.in_menu()) {
        if list.files.contains(p.exe) && dir.join(p.exe).is_file() && !(p.exe == SHELL && other.is_some()) {
            links.push((p.link(vi), dir.join(p.exe)));
        }
    }
    // Shortcuts of ours that are no longer wanted: another language, or a shell that another one has taken the place of.
    for name in list.links.clone() {
        if !links.iter().any(|l| l.0 == name) {
            remove_link(&menu.join(&name), &dir)?;
            list.links.remove(&name);
        }
    }
    let mut notes = Vec::new();
    for (name, exe) in &links {
        let link = menu.join(name);
        if link.exists() && !target(&link).is_some_and(|t| inside(&t, &dir.to_string_lossy())) {
            notes.push(w.say(&format!("Đã có lối tắt khác tên {name} nên giữ nguyên."), &format!("There is already another shortcut called {name}; it is left as it is.")));
            continue;
        }
        list.links.insert(name.clone());
        write_list(&dir, &list)?;
        apps::write_link(&link, &exe.to_string_lossy(), "", "Windows Shell").map_err(|e| at(&link, e.message()))?;
    }
    write_list(&dir, &list)?;
    register(&dir, &list)?;

    if let Some(path) = &other {
        notes.push(w.say(
            &format!("Barely đã có sẵn ở {path}: giữ nguyên bản đó và cài đặt của nó, không cài thêm."),
            &format!("Barely is already at {path}: that copy and its settings are left alone, and no other is installed."),
        ));
    }
    if o.default_files {
        let files = dir.join("files.exe");
        takeover::Part::ALL
            .into_iter()
            .try_for_each(|p| takeover::make_default(p, &files.to_string_lossy()))
            .map_err(|e| w.say(&format!("Đã cài xong, nhưng không đặt được Tệp để mở thư mục: {e}"), &format!("Installed, but folders could not be set to open with Files: {e}")))?;
    }
    let shell = dir.join(SHELL);
    if other.is_none() && (was_running || (!o.quiet && !in_place && names.iter().any(|n| n == SHELL))) {
        if let Err(e) = Command::new(&shell).current_dir(&dir).spawn() {
            notes.push(at(&shell, e));
        }
    }
    let mut text = w.say(&format!("Đã cài Windows Shell vào {}.", dir.display()), &format!("Windows Shell is installed in {}.", dir.display()));
    for n in notes {
        text += "\n\n";
        text += &n;
    }
    Ok(Done { text, code: 0, after: None })
}

/// Switches the takeover off and says what was left.
pub fn restore(vi: bool) -> Result<Done, String> {
    let w = Words(vi);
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
    let text = if report.changed { w.say("Thư mục lại mở như trước.", "Folders open as before.") } else { w.say("Không có gì cần khôi phục.", "There was nothing to restore.") };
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
    // Which language the task manager and the settings were shown in.
    let ours = var("LOCALAPPDATA")?.join("WindowsShell");
    files.extend(["tasks-language.txt", "settings-language.txt", buttons::SKIP_FILE].map(|f| ours.join(f)));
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
    if let Some(p) = still.first() {
        let name = p.name();
        return Err(w.say(&format!("{name} vẫn đang chạy. Hãy đóng nó rồi gỡ lại."), &format!("{name} is still running. Close it and uninstall again.")));
    }
    for name in SHELLS.iter().map(|s| s.0).chain([buttons::RUN_NAME]) {
        if util::reg_text(HKEY_CURRENT_USER, RUN, name).is_some_and(|c| inside(program_of(&c), &dir.to_string_lossy())) {
            util::reg_delete(HKEY_CURRENT_USER, RUN, name);
            util::reg_delete(HKEY_CURRENT_USER, APPROVED, name);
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
        forget_settings(other_shell(&dir, None).is_none())?;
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
