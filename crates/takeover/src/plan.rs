//! What is written, what is written down before, and what is put back.
//!
//! Keys are relative to the classes root (`HKCU\Software\Classes`; a private key in tests). The journal holds, for every value,
//! what was there (`before`, with its type and bytes, or nothing) and what we wrote (`ours`), and which keys did not exist.
//! It is written to disk in full before the first change. Turning off restores `before` only where the value is still one of
//! `ours`; a value somebody else changed since is left alone and reported. Every step can be repeated, so whatever was
//! interrupted is finished or undone by the next call.

use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::Path;

pub const REG_SZ: u32 = 1;

/// A registry value as it is: its type and its bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Value {
    pub kind: u32,
    pub data: Vec<u8>,
}

impl Value {
    pub fn text(s: &str) -> Value {
        Value { kind: REG_SZ, data: s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() }
    }
    /// The words of a text value.
    pub fn as_text(&self) -> String {
        let units: Vec<u16> = self.data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
        String::from_utf16_lossy(&units)
    }
}

/// The little of a registry that is needed. An empty `name` is the default value of a key.
pub trait Registry {
    fn get(&self, key: &str, name: &str) -> io::Result<Option<Value>>;
    fn key_exists(&self, key: &str) -> io::Result<bool>;
    /// Writes a value, creating the key and those above it as needed.
    fn set(&mut self, key: &str, name: &str, value: &Value) -> io::Result<()>;
    /// No error if the value or the key is not there.
    fn delete_value(&mut self, key: &str, name: &str) -> io::Result<()>;
    /// Removes a key only if it has no values and no keys below. No error otherwise.
    fn delete_if_empty(&mut self, key: &str) -> io::Result<()>;
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// The record of what was there before cannot be read. Nothing is changed on the strength of it.
    Journal(String),
}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error::Io(e)
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Journal(e) => write!(f, "before.json: {e}"),
        }
    }
}
impl std::error::Error for Error {}

/// A marker beside our commands, by which they are known even if the journal is lost.
const MARK: &str = "WindowsShell";
const MARK_VALUE: &str = "takeover";
const DELEGATE: &str = "DelegateExecute";
/// The class that Win+E starts.
const WIN_E: &str = r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";
/// What opens what: the class, the verb under it, and what follows the program in the command.
/// `Folder` is deliberately not here: it also covers Control Panel, This PC and other places that must stay with Explorer.
type Group = (&'static str, &'static str, &'static str);
static GROUPS: [Group; 3] = [("Directory", "open", r#""%1""#), ("Drive", "open", r#""%1""#), (WIN_E, "opennewwindow", "--this-pc")];

/// What can be switched on by itself. Each part has a record of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Folders and drives.
    Folders,
    /// The keys Win+E.
    WinE,
}
impl Part {
    pub const ALL: [Part; 2] = [Part::Folders, Part::WinE];
    fn groups(self) -> &'static [Group] {
        match self {
            Part::Folders => &GROUPS[..2],
            Part::WinE => &GROUPS[2..],
        }
    }
    /// The name of its record.
    pub fn journal(self) -> &'static str {
        match self {
            Part::Folders => "before.json",
            Part::WinE => "before-win-e.json",
        }
    }
}

/// The one program that everything is in. Before it, Tệp was a program of its own, `files.exe`.
const APP: &str = "windowsshell.exe";
const OPTION: &str = "--files ";

/// What has to follow the program before the thing to open.
fn option(exe: &str) -> &'static str {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    if name.eq_ignore_ascii_case(APP) {
        OPTION
    } else {
        ""
    }
}

fn command_key(class: &str, verb: &str) -> String {
    format!(r"{class}\shell\{verb}\command")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub key: String,
    pub name: String,
    pub value: Value,
}

/// Every value that is written while switched on, in the order of writing. The marker goes first, so that a command of ours
/// is never there without it.
pub fn wanted(part: Part, exe: &str) -> Vec<Wanted> {
    let mut out = Vec::new();
    let mut add = |key: String, name: &str, value: &str| out.push(Wanted { key, name: name.into(), value: Value::text(value) });
    for &(class, verb, tail) in part.groups() {
        let command = command_key(class, verb);
        add(command.clone(), MARK, MARK_VALUE);
        add(command.clone(), DELEGATE, "");
        add(command, "", &format!("\"{exe}\" {}{tail}", option(exe)));
        // The classes of folders and drives name no default verb of their own; with one, ours is taken.
        if verb == "open" {
            add(format!(r"{class}\shell"), "", "open");
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    key: String,
    name: String,
    before: Option<Value>,
    /// What we have written here, the latest last. More than one if the program has moved since.
    ours: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Journal {
    version: u32,
    entries: Vec<Entry>,
    /// Keys that did not exist before.
    created: Vec<String>,
}

fn load(path: &Path) -> Result<Option<Journal>, Error> {
    let text = match std::fs::read(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    match serde_json::from_slice::<Journal>(&text) {
        Ok(j) if j.version == 1 => Ok(Some(j)),
        Ok(j) => Err(Error::Journal(format!("unknown version {}", j.version))),
        Err(e) => Err(Error::Journal(e.to_string())),
    }
}

/// Written next to the old one, flushed, and then swapped in.
fn save(path: &Path, j: &Journal) -> Result<(), Error> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(&serde_json::to_vec_pretty(j).map_err(|e| Error::Journal(e.to_string()))?)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// A key and all above it, the highest first.
fn chain(key: &str) -> impl Iterator<Item = &str> {
    key.match_indices('\\').map(|(i, _)| &key[..i]).chain([key])
}

/// Whether a command is one that we write, whatever folder the program is in.
fn our_shape(command: &str) -> bool {
    let lower = command.to_lowercase();
    [("files.exe", ""), (APP, OPTION)]
        .iter()
        .any(|(name, option)| GROUPS.iter().any(|(_, _, tail)| lower.strip_suffix(&format!("\\{name}\" {option}{}", tail.to_lowercase())).is_some_and(|front| front.starts_with('"'))))
}

/// The program in the command of Win+E, if that command is ours.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn win_e(reg: &dyn Registry) -> Option<String> {
    let (class, verb, tail) = GROUPS[2];
    let key = command_key(class, verb);
    if reg.get(&key, MARK).ok()?? != Value::text(MARK_VALUE) {
        return None;
    }
    let command = reg.get(&key, "").ok()??.as_text();
    let (exe, rest) = command.strip_prefix('"')?.split_once('"')?;
    if rest.trim_start() != format!("{}{tail}", option(exe)) {
        return None;
    }
    our_shape(&command).then(|| exe.to_string())
}

/// Whether something of this part still opens with that very program.
pub fn leads_to(part: Part, reg: &dyn Registry, exe: &str) -> Result<bool, Error> {
    for w in wanted(part, exe).into_iter().filter(|w| w.name.is_empty() && w.key.ends_with("command")) {
        if reg.get(&w.key, "")?.as_ref() == Some(&w.value) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Removes what carries our marker, for when there is no journal to go by. What was there before is not known.
fn repair(part: Part, reg: &mut dyn Registry, report: &mut Report) -> Result<(), Error> {
    for &(class, verb, _) in part.groups() {
        let command = command_key(class, verb);
        if reg.get(&command, MARK)? != Some(Value::text(MARK_VALUE)) {
            continue;
        }
        report.changed = true;
        match reg.get(&command, "")? {
            Some(c) if !our_shape(&c.as_text()) => report.left.push(command.clone()),
            _ => {
                reg.delete_value(&command, "")?;
                reg.delete_value(&command, DELEGATE)?;
                let shell = format!(r"{class}\shell");
                if verb == "open" && reg.get(&shell, "")? == Some(Value::text("open")) {
                    reg.delete_value(&shell, "")?;
                }
            }
        }
        reg.delete_value(&command, MARK)?;
        let keys: Vec<&str> = chain(&command).collect();
        for key in keys.into_iter().rev() {
            reg.delete_if_empty(key)?;
        }
    }
    Ok(())
}

/// Switches on, or finishes switching on, or points an earlier switch at a program that moved.
pub fn enable(part: Part, reg: &mut dyn Registry, journal: &Path, exe: &str) -> Result<(), Error> {
    let old = load(journal)?;
    if old.is_none() {
        // Left over from a journal that was lost: it must not be taken for what was there before.
        repair(part, reg, &mut Report::default())?;
    }
    let mut j = old.unwrap_or(Journal { version: 1, entries: Vec::new(), created: Vec::new() });
    let wanted = wanted(part, exe);
    for w in &wanted {
        for key in chain(&w.key) {
            if !reg.key_exists(key)? && !j.created.iter().any(|c| c == key) {
                j.created.push(key.to_string());
            }
        }
        let now = reg.get(&w.key, &w.name)?;
        match j.entries.iter_mut().find(|e| e.key == w.key && e.name == w.name) {
            Some(e) => {
                // Somebody else wrote here since: that is what undoing has to bring back now.
                if now != e.before && !now.as_ref().is_some_and(|n| e.ours.contains(n)) {
                    e.before = now;
                }
                e.ours.retain(|v| *v != w.value);
                e.ours.push(w.value.clone());
            }
            None => j.entries.push(Entry { key: w.key.clone(), name: w.name.clone(), before: now, ours: vec![w.value.clone()] }),
        }
    }
    save(journal, &j)?;
    for w in &wanted {
        reg.set(&w.key, &w.name, &w.value)?;
    }
    Ok(())
}

/// What undoing did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Whether there was anything of ours.
    pub changed: bool,
    /// Keys that somebody else has changed since, and that were left as they are.
    pub left: Vec<String>,
}

impl Report {
    pub fn add(&mut self, other: Report) {
        self.changed |= other.changed;
        self.left.extend(other.left);
    }
}

/// Switches off: puts back what was there. Can be repeated until it succeeds.
pub fn disable(part: Part, reg: &mut dyn Registry, journal: &Path) -> Result<Report, Error> {
    let mut report = Report::default();
    let j = match load(journal) {
        Ok(Some(j)) => j,
        Ok(None) => {
            repair(part, reg, &mut report)?;
            return Ok(report);
        }
        Err(Error::Journal(_)) => {
            // Kept for whoever wants to look; what carries the marker is removed all the same.
            repair(part, reg, &mut report)?;
            std::fs::rename(journal, journal.with_extension("bad.json"))?;
            return Ok(report);
        }
        Err(e) => return Err(e),
    };
    report.changed = true;
    // Who took over a command since keeps the whole of that class as they left it.
    let mut taken = Vec::new();
    for &(class, verb, _) in part.groups() {
        let command = command_key(class, verb);
        if let Some(e) = j.entries.iter().find(|e| e.key == command && e.name.is_empty()) {
            let now = reg.get(&command, "")?;
            if now != e.before && !now.as_ref().is_some_and(|n| e.ours.contains(n)) {
                taken.push(class);
                report.left.push(command);
            }
        }
    }
    // Backwards: the marker goes last.
    for e in j.entries.iter().rev() {
        let now = reg.get(&e.key, &e.name)?;
        if now == e.before {
            continue;
        }
        let ours = now.as_ref().is_some_and(|n| e.ours.contains(n));
        if e.name != MARK && taken.iter().any(|class| e.key.starts_with(&format!(r"{class}\"))) {
            continue;
        }
        if !ours {
            report.left.push(if e.name.is_empty() { e.key.clone() } else { format!(r"{} [{}]", e.key, e.name) });
            continue;
        }
        match &e.before {
            Some(v) => reg.set(&e.key, &e.name, v)?,
            None => reg.delete_value(&e.key, &e.name)?,
        }
    }
    let mut created = j.created.clone();
    created.sort_by_key(|k| std::cmp::Reverse(k.matches('\\').count()));
    for key in &created {
        reg.delete_if_empty(key)?;
    }
    std::fs::remove_file(journal)?;
    Ok(report)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    /// Every value is as we want it, for this program.
    On,
    /// Something of ours is there, but not all of it: interrupted, changed by someone, or for a copy elsewhere.
    Partial,
}

impl Status {
    /// Of both parts together.
    pub fn both([a, b]: [Status; 2]) -> Status {
        if a == b {
            a
        } else {
            Status::Partial
        }
    }
}

pub fn status(part: Part, reg: &dyn Registry, journal: &Path, exe: &str) -> Result<Status, Error> {
    let mut all = true;
    for w in wanted(part, exe) {
        all &= reg.get(&w.key, &w.name)?.as_ref() == Some(&w.value);
    }
    if all {
        return Ok(Status::On);
    }
    let mut marked = false;
    for &(class, verb, _) in part.groups() {
        marked |= reg.get(&command_key(class, verb), MARK)?.is_some();
    }
    Ok(if marked || journal.exists() { Status::Partial } else { Status::Off })
}

#[cfg(test)]
mod tests;
