//! What the installer decides without Windows: which files and shortcuts are ours, and what it may delete.

use std::collections::BTreeSet;

/// A program that is installed if it lies beside `setup.exe`.
pub struct Program {
    pub exe: &'static str,
    /// Its name in the Start menu, in Vietnamese and in English. Empty: it has no place there.
    link: [&'static str; 2],
}
impl Program {
    pub fn in_menu(&self) -> bool {
        !self.link[0].is_empty()
    }
    pub fn link(&self, vietnamese: bool) -> String {
        format!("{}.lnk", self.link[usize::from(!vietnamese)])
    }
}
pub const PROGRAMS: [Program; 5] = [
    Program { exe: "barely.exe", link: ["Barely", "Barely"] },
    Program { exe: "files.exe", link: ["Tệp", "Windows Shell Files"] },
    Program { exe: "tasks.exe", link: ["Tác vụ", "Windows Shell Tasks"] },
    Program { exe: "settings.exe", link: ["Cài đặt Windows Shell", "Windows Shell Settings"] },
    // Switched on in the settings.
    Program { exe: "buttons.exe", link: ["", ""] },
];
/// Those that have no window to close, and end when they are asked to with `--quit`.
pub const QUIET: [&str; 2] = ["barely.exe", "buttons.exe"];
/// What the first installer called its shortcuts, so that an update takes them away.
const EARLIER_LINKS: [&str; 2] = ["Files.lnk", "Task Manager.lnk"];
pub const SETUP: &str = "setup.exe";
pub const LIST: &str = "installed.txt";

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
                Some(("file", n)) if n == SETUP || PROGRAMS.iter().any(|p| p.exe == n) => {
                    out.files.insert(n.to_string());
                }
                Some(("link", n)) if EARLIER_LINKS.contains(&n) || PROGRAMS.iter().any(|p| p.in_menu() && (p.link(true) == n || p.link(false) == n)) => {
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
    fn the_names_in_both_languages() {
        let links = |vi| PROGRAMS.iter().filter(|p| p.in_menu()).map(|p| p.link(vi)).collect::<Vec<_>>();
        assert_eq!(links(true), ["Barely.lnk", "Tệp.lnk", "Tác vụ.lnk", "Cài đặt Windows Shell.lnk"]);
        assert_eq!(links(false), ["Barely.lnk", "Windows Shell Files.lnk", "Windows Shell Tasks.lnk", "Windows Shell Settings.lnk"]);
        assert_eq!(aside("files.exe"), ["files.old.exe", "files.new.exe"]);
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
