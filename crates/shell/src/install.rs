//! Everything written outside the data folder: starting with Windows, the installed copy, and
//! the connection to Claude Code. All of it belongs to the current user and can be undone.
use smooth_core::i18n::tr;
use smooth_core::store::write_atomic;
use smooth_core::{APP, BEFORE, WAS};
use smooth_platform::{one, util};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows::core::{Error, HSTRING};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::*;

type Done = windows::core::Result<()>;

fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
fn wrong(m: impl std::fmt::Display) -> Error {
    Error::new(E_FAIL, m.to_string())
}

pub fn autostart() -> bool {
    one::starts()
}
pub fn set_autostart(on: bool) -> Done {
    one::set_starts(on, buttons::wanted())
}

fn folder(var: &str, rest: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_default()).join(rest)
}

/// Installing and removing is the business of `setup.exe`, which lies beside this program wherever that came from.
pub fn setup(what: &str) -> Done {
    let setup = exe().with_file_name("setup.exe");
    if !setup.is_file() {
        return Err(wrong(format!("setup.exe? {}", setup.display())));
    }
    // Not from the folder that may be removed.
    Command::new(setup).arg(what).current_dir(std::env::temp_dir()).spawn().map(drop).map_err(wrong)
}

/// After an update: *Installed apps* in Windows should show the version that is there now.
pub fn refresh() {
    let to = exe();
    // Also the names it had: a copy from then keeps its place until the installer moves it.
    for name in ["WindowsShell", BEFORE, WAS] {
        let entry = format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{name}");
        let here = util::reg_text(HKEY_CURRENT_USER, &entry, "InstallLocation").is_some_and(|p| to.parent().is_some_and(|d| d.as_os_str().eq_ignore_ascii_case(p.trim_end_matches('\\'))));
        if !here || util::reg_text(HKEY_CURRENT_USER, &entry, "DisplayVersion").is_none() {
            continue;
        }
        let size = to.metadata().map(|m| m.len() / 1024).unwrap_or(0) as u32;
        let _ = util::reg_set_text(HKEY_CURRENT_USER, &entry, "DisplayVersion", env!("CARGO_PKG_VERSION"));
        let _ = util::reg_set_u32(HKEY_CURRENT_USER, &entry, "EstimatedSize", size);
    }
}

/// This copy takes the place of the one that was there: what Claude Code ran of it runs this one from now on.
pub fn adopt(old: &Path) -> Result<(), String> {
    claude_moved(old, &exe())
}
/// Before the program is removed: Claude Code gets back what it had. Lists and settings stay.
pub fn let_go() -> Result<(), String> {
    claude_undo()?;
    claude_hooks(false)?;
    // Both were only there to give back what the settings of Claude Code were.
    for f in [earlier_line(), before_us(&claude_settings())] {
        let _ = std::fs::remove_file(f);
    }
    Ok(())
}

pub fn failed(e: &Error) {
    if util::var("TEST").is_some() {
        return eprintln!("{e}");
    }
    unsafe {
        MessageBoxW(None, &HSTRING::from(e.message()), &HSTRING::from(APP), MB_OK | MB_ICONERROR);
    }
}

// Claude Code tells its status line command how much of the limits is used. Being that command
// is the documented way to know, and needs no access to the user's account.

const FLAG: &str = "--claude-statusline";

fn claude_settings() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| folder("USERPROFILE", ".claude")).join("settings.json")
}
/// How the settings of Claude Code were before Barely first changed them.
fn before_us(settings: &Path) -> PathBuf {
    // One made under the earlier name is from before that.
    let was = settings.with_extension("json.before-smooth");
    if was.exists() {
        was
    } else {
        settings.with_extension("json.before-barely")
    }
}
/// The status line the user had before, which keeps working.
fn earlier_line() -> PathBuf {
    util::data_dir().join("claude-line.txt")
}
fn read_settings() -> Result<serde_json::Map<String, serde_json::Value>, String> {
    let p = claude_settings();
    match std::fs::read_to_string(&p) {
        Ok(t) if t.trim().is_empty() => Ok(Default::default()),
        Ok(t) => match serde_json::from_str(t.trim_start_matches('\u{feff}')) {
            Ok(serde_json::Value::Object(m)) => Ok(m),
            // Better not to touch a file we do not understand.
            _ => Err(format!("{}: {}", tr("This file cannot be read"), p.display())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(e.to_string()),
    }
}
fn write_settings(m: serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(m)).map_err(|e| e.to_string())?;
    write_atomic(&claude_settings(), (text + "\n").as_bytes()).map_err(|e| e.to_string())
}
fn line_of(m: &serde_json::Map<String, serde_json::Value>) -> Option<&str> {
    m.get("statusLine")?.get("command")?.as_str()
}
/// Connected, and to a copy of Barely that is still there: whoever moves or deletes it can connect again.
pub fn claude_ready() -> bool {
    read_settings().is_ok_and(|m| line_of(&m).is_some_and(|l| l.contains(FLAG) && copy(l).is_none_or(|p| p.is_file())))
}
/// Which copy of Barely a status line runs. `None` if that is not plain to see: whoever has put a command of their own around it knows better.
fn copy(line: &str) -> Option<&Path> {
    let before = line.split_once(FLAG)?.0.trim();
    let p = before.strip_prefix('"').and_then(|p| p.strip_suffix('"')).unwrap_or(before);
    (Path::new(p).is_absolute() && !p.contains('"') && p.matches(':').count() == 1).then_some(Path::new(p))
}
/// The settings as they were before the first change.
fn keep_copy() -> Result<(), String> {
    let p = claude_settings();
    let copy = before_us(&p);
    if p.exists() && !copy.exists() {
        std::fs::copy(&p, &copy).map_err(|e| e.to_string())?;
    }
    Ok(())
}
/// This program, for whatever shell Claude Code uses.
fn own_path() -> String {
    shell_path(&exe())
}
/// Forward slashes work in all of them.
fn shell_path(p: &Path) -> String {
    let path = util::short_path(p).replace('\\', "/");
    if path.contains(' ') {
        format!("\"{path}\"")
    } else {
        path
    }
}
/// Called only when the user asks for it.
pub fn claude_setup() -> Result<(), String> {
    let mut m = read_settings()?;
    let p = claude_settings();
    if !p.parent().is_some_and(|d| d.is_dir()) {
        return Err(tr("Claude Code was not found on this computer").into());
    }
    match line_of(&m) {
        Some(c) if c.contains(FLAG) => {}
        Some(c) => write_atomic(&earlier_line(), c.as_bytes()).map_err(|e| e.to_string())?,
        None => {
            let _ = std::fs::remove_file(earlier_line());
        }
    }
    keep_copy()?;
    let path = own_path();
    let mut line = m.get("statusLine").and_then(|l| l.as_object()).cloned().unwrap_or_default();
    line.insert("type".into(), "command".into());
    line.insert("command".into(), format!("{path} {FLAG}").into());
    m.insert("statusLine".into(), line.into());
    write_settings(m)
}
/// A status line and hooks that ran the one copy run the other from now on. Those of any third one stay.
fn claude_moved(from: &Path, to: &Path) -> Result<(), String> {
    use smooth_core::claude::{attach, attached_to};
    let mut m = read_settings()?;
    let was = m.clone();
    let (from, to) = (shell_path(from), shell_path(to));
    if let Some(line) = line_of(&m).filter(|l| l.contains(FLAG) && l.contains(&from)).map(|l| l.replace(&from, &to)) {
        m["statusLine"]["command"] = line.into();
    }
    if attached_to(&m, &from) {
        attach(&mut m, &format!("{to} {}", smooth_core::claude::FLAG));
    }
    if m == was {
        Ok(())
    } else {
        write_settings(m)
    }
}
/// Give the user their own status line back, and forget what Claude Code told.
pub fn claude_undo() -> Result<(), String> {
    let _ = std::fs::remove_file(crate::jobs::claude_file());
    let mut m = read_settings()?;
    if !line_of(&m).is_some_and(|c| c.contains(FLAG)) {
        return Ok(());
    }
    match std::fs::read_to_string(earlier_line()) {
        Ok(c) => m["statusLine"]["command"] = c.into(),
        Err(_) => {
            m.shift_remove("statusLine");
        }
    }
    write_settings(m)
}

/// Let Claude Code tell what its sessions do, or no longer. Called only when the user asks for it.
pub fn claude_hooks(on: bool) -> Result<(), String> {
    use smooth_core::claude::{attach, attached, detach, FLAG};
    let mut m = read_settings()?;
    let was = m.clone();
    if on {
        if !claude_settings().parent().is_some_and(|d| d.is_dir()) {
            return Err(tr("Claude Code was not found on this computer").into());
        }
        if !attach(&mut m, &format!("{} {FLAG}", own_path())) {
            return Err(format!("{}: {}", tr("This file cannot be read"), claude_settings().display()));
        }
        if m == was {
            return Ok(());
        }
        keep_copy()?;
    } else if attached(&m) {
        detach(&mut m);
    } else {
        return Ok(());
    }
    write_settings(m)
}
/// The hook itself: pass on what matters, and never say a word, which would be taken for an answer.
pub fn claude_hook() {
    let mut json = String::new();
    let _ = std::io::stdin().read_to_string(&mut json);
    if let Some(mut t) = smooth_core::claude::hear(&json) {
        (t.window, t.unsure) = smooth_platform::kin::window(&t.project);
        crate::win::tell(&t);
    }
}

/// Windows would look in its own folder first and find the `bash` of its Linux subsystem there.
fn git_bash() -> Option<PathBuf> {
    let windows = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()).to_lowercase();
    let path = std::env::var_os("PATH")?;
    let told = std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from);
    let found = std::env::split_paths(&path).filter(|d| {
        let d = d.to_string_lossy().to_lowercase();
        !d.starts_with(&windows) && !d.contains("windowsapps")
    });
    told.into_iter().chain(found.map(|d| d.join("bash.exe"))).find(|p| p.is_file())
}

/// The status line itself: remember the limits, then print what the user's own line prints.
pub fn claude_line() {
    let mut json = String::new();
    let _ = std::io::stdin().read_to_string(&mut json);
    let plan = smooth_core::usage::claude(&json, util::now());
    if plan.is_some() {
        let _ = write_atomic(&crate::jobs::claude_file(), json.as_bytes());
    }
    if let Ok(line) = std::fs::read_to_string(earlier_line()) {
        let bash = (std::env::var_os("MSYSTEM").is_some() || std::env::var_os("SHELL").is_some()).then(git_bash).flatten();
        let args = if bash.is_some() { &["-c"][..] } else { &["-NoProfile", "-Command"][..] };
        let mut c = Command::new(bash.unwrap_or("powershell.exe".into()));
        c.args(args).arg(line).stdin(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0);
        if let Ok(mut p) = c.spawn() {
            if let Some(mut i) = p.stdin.take() {
                let _ = i.write_all(json.as_bytes());
            }
            let _ = p.wait();
            return;
        }
    }
    let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
    let ai = smooth_core::config::Config::load(&crate::app::file("config.toml")).ai;
    let left = if ai.count == smooth_core::config::Count::Left { " left" } else { "" };
    let mut out = v.pointer("/model/display_name").and_then(|m| m.as_str()).unwrap_or("Claude").to_string();
    for w in plan.iter().flat_map(|p| &p.windows) {
        out += &format!(" · {} {:.0}%{left}", if w.length < 86400 { "5h" } else { "7d" }, ai.shown(w.used / 100.0) * 100.0);
    }
    println!("{out}");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hooks_come_and_go_and_leave_the_rest_alone() {
        let dir = std::env::temp_dir().join(format!("smooth-claude-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("CLAUDE_CONFIG_DIR", &dir);
        let file = dir.join("settings.json");
        let before = r#"{"model":"opus","hooks":{"Stop":[{"hooks":[{"type":"command","command":"echo hi"}]}]}}"#;
        std::fs::write(&file, before).unwrap();
        let read = |p: &Path| serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(p).unwrap()).unwrap();
        claude_hooks(true).unwrap();
        assert_eq!(read(&file)["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert!(read(&file)["hooks"]["PermissionRequest"][0]["hooks"][0]["command"].as_str().unwrap().ends_with(smooth_core::claude::FLAG));
        claude_hooks(false).unwrap();
        let first: serde_json::Value = serde_json::from_str(before).unwrap();
        assert_eq!((read(&file), read(&dir.join("settings.json.before-barely"))), (first.clone(), first));
        // A copy that moves takes a status line along that ran it, and leaves any other alone.
        let line = |c: &str| std::fs::write(&file, serde_json::json!({ "statusLine": { "type": "command", "command": c } }).to_string()).unwrap();
        let (old, new) = (Path::new(r"C:\P\Smooth\smooth.exe"), Path::new(r"C:\P\Barely\barely.exe"));
        for (was, now) in [("C:/P/Smooth/smooth.exe --claude-statusline", "C:/P/Barely/barely.exe --claude-statusline"), ("ccusage statusline", "ccusage statusline")] {
            line(was);
            claude_moved(old, new).unwrap();
            assert_eq!(read(&file)["statusLine"]["command"], now);
        }
        // A file nobody can read stays as it is.
        std::fs::write(&file, "{ nonsense").unwrap();
        assert!(claude_hooks(true).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ nonsense");
        std::env::remove_var("CLAUDE_CONFIG_DIR");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn knows_which_copy_a_status_line_runs() {
        assert_eq!(copy("C:/Apps/barely.exe --claude-statusline"), Some(Path::new("C:/Apps/barely.exe")));
        assert_eq!(copy("\"C:/My Apps/barely.exe\" --claude-statusline"), Some(Path::new("C:/My Apps/barely.exe")));
        for own in [
            "bash -c 'C:/Apps/barely.exe --claude-statusline | head -1'",
            "& \"C:/Apps/barely.exe\" --claude-statusline",
            "C:/wrap.exe C:/Apps/barely.exe --claude-statusline",
            "~/barely.exe --claude-statusline",
            "ccusage statusline",
        ] {
            assert_eq!(copy(own), None, "{own}");
        }
    }
}
