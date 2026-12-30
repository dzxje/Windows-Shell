//! What the installer decides without Windows: which files and shortcuts are ours, and what it may delete.

use std::collections::BTreeSet;

/// The one program. `setup.exe` installs it from beside itself.
pub const APP: &str = "WindowsShell.exe";
/// What it was before: programs of their own, and later their files are taken away.
pub const EARLIER: [&str; 5] = ["barely.exe", "files.exe", "tasks.exe", "settings.exe", "buttons.exe"];
/// Those that have no window to close, and end when they are asked to with `--quit`.
pub const QUIET: [&str; 4] = ["windowsshell.exe", "barely.exe", "smooth.exe", "buttons.exe"];
/// Names in the Start menu, in Vietnamese and in English: the taskbar, then Tệp, Tác vụ and Cài đặt.
pub const LINKS: [[&str; 2]; 4] = [["Windows Shell", "Windows Shell"], ["Tệp", "Windows Shell Files"], ["Tác vụ", "Windows Shell Tasks"], ["Cài đặt Windows Shell", "Windows Shell Settings"]];
/// What earlier installers called their shortcuts, so that an update takes them away.
const EARLIER_LINKS: [&str; 3] = ["Barely", "Files", "Task Manager"];
pub const SETUP: &str = "setup.exe";
pub const LIST: &str = "installed.txt";

fn known_link(name: &str) -> bool {
    name.strip_suffix(".lnk").is_some_and(|n| EARLIER_LINKS.contains(&n) || LINKS.iter().flatten().any(|l| *l == n))
}

/// What was on before, in either form, and what has to be on afterwards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Was {
    pub bar: bool,
    pub buttons: bool,
}
impl Was {
    /// The options to start the one program with, if at all. Whoever had only the round buttons gets only those.
    pub fn options(self) -> Option<&'static [&'static str]> {
        match self {
            Was { bar: true, .. } => Some(&[]),
            Was { buttons: true, .. } => Some(&["--buttons"]),
            _ => None,
        }
    }
    /// The same as an entry that starts it with Windows.
    pub fn command(self, exe: &str) -> Option<String> {
        self.options().map(|o| o.iter().fold(format!("\"{exe}\""), |all, o| format!("{all} {o}")))
    }
}

/// The names beside a program while it is being replaced, by us or by the updater of the shell.
pub fn aside(exe: &str) -> [String; 2] {
    let stem = exe.strip_suffix(".exe").unwrap_or(exe);
    [format!("{stem}.old.exe"), format!("{stem}.new.exe")]
}

/// What we have put on this computer. Only what is in here is ever deleted.
#[derive(Debug, Default, PartialEq)]
pub struct Installed {
    /// Names of files in the program folder.
    pub files: BTreeSet<String>,
    /// Names of shortcuts in the Start menu.
    pub links: BTreeSet<String>,
}
impl Installed {
    /// Takes only names that we could have written: a changed list cannot make us delete anything else.
    pub fn parse(text: &str) -> Installed {
        let mut out = Installed::default();
        for line in text.lines() {
            match line.split_once(' ') {
                Some(("file", n)) if n == SETUP || n == APP || EARLIER.contains(&n) => {
                    out.files.insert(n.to_string());
                }
                Some(("link", n)) if known_link(n) => {
                    out.links.insert(n.to_string());
                }
                _ => {}
            }
        }
        out
    }
    pub fn text(&self) -> String {
        let files = self.files.iter().map(|f| format!("file {f}\n"));
        files.chain(self.links.iter().map(|l| format!("link {l}\n"))).collect()
    }
}

/// Whether a path lies in a folder, as Windows compares names.
pub fn inside(path: &str, folder: &str) -> bool {
    let tidy = |p: &str| p.trim().trim_matches('"').replace('/', "\\").to_lowercase();
    let (path, folder) = (tidy(path), tidy(folder));
    let folder = folder.trim_end_matches('\\');
    !folder.is_empty() && path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('\\') && !rest.split('\\').any(|part| part == ".."))
}

/// The program of a command line such as `"C:\a b\smooth.exe" --try`.
pub fn program_of(command: &str) -> &str {
    let c = command.trim();
    match c.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(rest),
        None => c.to_ascii_lowercase().find(".exe").map_or(c, |i| &c[..i + 4]),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Install,
    Uninstall,
    Restore,
}

#[derive(Debug, Default, PartialEq)]
pub struct Options {
    pub action: Option<Action>,
    pub quiet: bool,
    pub default_files: bool,
    pub forget_settings: bool,
}

/// `None` for anything that is not understood: an installer should not guess.
pub fn options(args: &[String]) -> Option<Options> {
    let mut o = Options::default();
    for a in args {
        let action = match a.as_str() {
            "--install" => Action::Install,
            "--uninstall" => Action::Uninstall,
            "--restore" => Action::Restore,
            "--quiet" => {
                o.quiet = true;
                continue;
            }
            "--default-files" => {
                o.default_files = true;
                continue;
            }
            "--forget-settings" => {
                o.forget_settings = true;
                continue;
            }
            _ => return None,
        };
        if o.action.replace(action).is_some_and(|before| before != action) {
            return None;
        }
    }
    (!o.quiet || o.action.is_some()).then_some(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_changed_list_names_nothing_of_others() {
        let text = "file files.exe\nfile setup.exe\nfile ..\\x.exe\nfile C:\\Windows\\notepad.exe\nfile notes.txt\nlink Tệp.lnk\nlink ..\\..\\a.lnk\nlink Word.lnk\nlink Files.lnk\nnonsense\n";
        let got = Installed::parse(text);
        assert_eq!(got.text(), "file files.exe\nfile setup.exe\nlink Files.lnk\nlink Tệp.lnk\n");
        assert_eq!(Installed::parse(&got.text()), got);
    }
    #[test]
    fn what_is_inside_our_folder() {
        let ours = r"C:\Users\an\AppData\Local\Programs\WindowsShell";
        assert!(inside(r#""c:\users\AN\appdata\local\programs\windowsshell\files.exe""#, ours));
        assert!(!inside(r"C:\Users\an\AppData\Local\Programs\WindowsShell2\files.exe", ours));
        assert!(!inside(r"C:\Users\an\AppData\Local\Programs\WindowsShell\..\Smooth\smooth.exe", ours));
        assert!(!inside(ours, ours));
        assert!(!inside(r"C:\x", ""));
    }
    #[test]
    fn the_program_of_a_command() {
        assert_eq!(program_of(r#""C:\a b\smooth.exe" --try"#), r"C:\a b\smooth.exe");
        assert_eq!(program_of(r"C:\a b\Smooth.EXE --try"), r"C:\a b\Smooth.EXE");
        assert_eq!(program_of("x"), "x");
    }
    #[test]
    fn earlier_names_are_known_but_not_others() {
        let text = "file WindowsShell.exe\nfile barely.exe\nfile windowsshell.old.exe\nlink Barely.lnk\nlink Windows Shell.lnk\nlink Barely\nlink Barely.lnk.lnk\n";
        assert_eq!(Installed::parse(text).text(), "file WindowsShell.exe\nfile barely.exe\nlink Barely.lnk\nlink Windows Shell.lnk\n");
        assert_eq!(aside("files.exe"), ["files.old.exe", "files.new.exe"]);
    }
    #[test]
    fn what_was_on_stays_on() {
        let was = |bar, buttons| Was { bar, buttons }.command(r"C:\a b\WindowsShell.exe");
        assert_eq!(was(true, true).as_deref(), Some(r#""C:\a b\WindowsShell.exe""#));
        assert_eq!(was(true, false), was(true, true));
        assert_eq!(was(false, true).as_deref(), Some(r#""C:\a b\WindowsShell.exe" --buttons"#));
        assert_eq!(was(false, false), None);
    }
    #[test]
    fn command_lines() {
        let o = |a: &[&str]| options(&a.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        assert_eq!(o(&[]), Some(Options::default()));
        assert_eq!(o(&["--install", "--quiet", "--default-files"]), Some(Options { action: Some(Action::Install), quiet: true, default_files: true, forget_settings: false }));
        assert_eq!(o(&["--restore"]).unwrap().action, Some(Action::Restore));
        assert_eq!(o(&["--install", "--uninstall"]), None);
        assert_eq!(o(&["--quiet"]), None);
        assert_eq!(o(&["--unistall"]), None);
    }
}
