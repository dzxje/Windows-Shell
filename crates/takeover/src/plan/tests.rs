use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// A registry in memory, which can be made to stop working after a number of changes.
#[derive(Clone, Default, PartialEq, Debug)]
struct Fake {
    keys: BTreeSet<String>,
    values: BTreeMap<(String, String), Value>,
    left: Option<u32>,
}
impl Fake {
    fn change(&mut self) -> io::Result<()> {
        match &mut self.left {
            Some(0) => Err(io::Error::other("power cut")),
            Some(n) => {
                *n -= 1;
                Ok(())
            }
            None => Ok(()),
        }
    }
    fn put(&mut self, key: &str, name: &str, value: Value) {
        self.set(key, name, &value).unwrap();
    }
    fn holds(&self) -> (BTreeSet<String>, BTreeMap<(String, String), Value>) {
        (self.keys.clone(), self.values.clone())
    }
}
impl Registry for Fake {
    fn get(&self, key: &str, name: &str) -> io::Result<Option<Value>> {
        Ok(self.values.get(&(key.into(), name.into())).cloned())
    }
    fn key_exists(&self, key: &str) -> io::Result<bool> {
        Ok(self.keys.contains(key))
    }
    fn set(&mut self, key: &str, name: &str, value: &Value) -> io::Result<()> {
        self.change()?;
        self.keys.extend(chain(key).map(str::to_string));
        self.values.insert((key.into(), name.into()), value.clone());
        Ok(())
    }
    fn delete_value(&mut self, key: &str, name: &str) -> io::Result<()> {
        self.change()?;
        self.values.remove(&(key.into(), name.into()));
        Ok(())
    }
    fn delete_if_empty(&mut self, key: &str) -> io::Result<()> {
        self.change()?;
        let below = format!(r"{key}\");
        if !self.values.keys().any(|k| k.0 == key) && !self.keys.iter().any(|k| k.starts_with(&below)) {
            self.keys.remove(key);
        }
        Ok(())
    }
}

struct Journals(PathBuf);
impl Journals {
    fn new() -> Journals {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("takeover-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
        std::fs::create_dir_all(&p).unwrap();
        Journals(p)
    }
    fn file(&self) -> PathBuf {
        self.0.join("before.json")
    }
}
impl Drop for Journals {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const EXE: &str = r"C:\Users\Nguyễn\AppData\Local\Programs\WindowsShell\files.exe";
const DIR_COMMAND: &str = r"Directory\shell\open\command";

/// A computer where another program has been here before.
fn used() -> Fake {
    let mut r = Fake::default();
    r.put(r"Directory\shell", "", Value { kind: 2, data: vec![110, 0, 0, 0] });
    r.put(DIR_COMMAND, "Other", Value { kind: 4, data: vec![1, 0, 0, 0] });
    r.put(DIR_COMMAND, "", Value::text(r#""C:\other.exe" "%1""#));
    r.put(r"Directory\shell\cmd", "", Value::text("x"));
    r.keys.insert("Drive".into());
    r
}

#[test]
fn what_is_written_is_exactly_this() {
    let v: Vec<(String, String, String)> = wanted("f.exe").into_iter().map(|w| (w.key, w.name, w.value.as_text())).collect();
    let row = |k: &str, n: &str, d: &str| (k.to_string(), n.to_string(), d.to_string());
    let e = r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command";
    let mut want = Vec::new();
    for class in ["Directory", "Drive"] {
        let c = format!(r"{class}\shell\open\command");
        want.extend([row(&c, "WindowsShell", "takeover"), row(&c, "DelegateExecute", ""), row(&c, "", "\"f.exe\" \"%1\""), row(&format!(r"{class}\shell"), "", "open")]);
    }
    want.extend([row(e, "WindowsShell", "takeover"), row(e, "DelegateExecute", ""), row(e, "", "\"f.exe\" --this-pc")]);
    assert_eq!(v, want);
}

#[test]
fn on_and_off_leaves_nothing_behind() {
    for start in [Fake::default(), used()] {
        let (mut r, j) = (start.clone(), Journals::new());
        assert_eq!(status(&r, &j.file(), EXE).unwrap(), Status::Off);
        enable(&mut r, &j.file(), EXE).unwrap();
        assert_eq!(status(&r, &j.file(), EXE).unwrap(), Status::On);
        // Twice is the same as once.
        let saved = std::fs::read(j.file()).unwrap();
        enable(&mut r, &j.file(), EXE).unwrap();
        assert_eq!(std::fs::read(j.file()).unwrap(), saved);
        let report = disable(&mut r, &j.file()).unwrap();
        assert_eq!((report.changed, report.left), (true, vec![]));
        assert_eq!(r.holds(), start.holds());
        assert!(!j.file().exists());
        assert_eq!(disable(&mut r, &j.file()).unwrap(), Report::default());
    }
}

#[test]
fn interrupted_anywhere_it_can_be_undone_or_finished() {
    for start in [Fake::default(), used()] {
        let mut full = start.clone();
        let j = Journals::new();
        enable(&mut full, &j.file(), EXE).unwrap();
        for n in 0..wanted(EXE).len() as u32 {
            for finish in [false, true] {
                let (mut r, j) = (start.clone(), Journals::new());
                r.left = Some(n);
                assert!(enable(&mut r, &j.file(), EXE).is_err());
                r.left = None;
                if finish {
                    enable(&mut r, &j.file(), EXE).unwrap();
                    assert_eq!(r.holds(), full.holds(), "after {n}");
                }
                assert!(disable(&mut r, &j.file()).unwrap().left.is_empty(), "after {n}");
                assert_eq!(r.holds(), start.holds(), "after {n}");
            }
        }
        // And while switching off.
        for n in 0..30 {
            let (mut r, j) = (start.clone(), Journals::new());
            enable(&mut r, &j.file(), EXE).unwrap();
            r.left = Some(n);
            let first = disable(&mut r, &j.file());
            r.left = None;
            if first.is_err() {
                assert!(j.file().exists());
                disable(&mut r, &j.file()).unwrap();
            }
            assert_eq!(r.holds(), start.holds(), "after {n}");
        }
    }
}

#[test]
fn what_somebody_else_changed_is_left_alone() {
    let (mut r, j) = (used(), Journals::new());
    enable(&mut r, &j.file(), EXE).unwrap();
    let theirs = Value::text("\"D:\\new.exe\" \"%1\"");
    r.put(DIR_COMMAND, "", theirs.clone());
    let report = disable(&mut r, &j.file()).unwrap();
    assert_eq!(report.left, [DIR_COMMAND]);
    assert_eq!(r.get(DIR_COMMAND, "").unwrap(), Some(theirs));
    // Their command keeps what goes with it; our marker goes.
    assert_eq!(r.get(DIR_COMMAND, DELEGATE).unwrap(), Some(Value::text("")));
    assert_eq!(r.get(DIR_COMMAND, MARK).unwrap(), None);
    assert_eq!(r.get(r"Drive\shell\open\command", "").unwrap(), None);
    assert!(!r.keys.contains("CLSID"));
}

#[test]
fn switching_on_again_after_somebody_else_brings_back_theirs() {
    let (mut r, j) = (Fake::default(), Journals::new());
    enable(&mut r, &j.file(), EXE).unwrap();
    let theirs = Value::text("\"D:\\new.exe\" \"%1\"");
    r.put(DIR_COMMAND, "", theirs.clone());
    assert_eq!(status(&r, &j.file(), EXE).unwrap(), Status::Partial);
    enable(&mut r, &j.file(), EXE).unwrap();
    disable(&mut r, &j.file()).unwrap();
    assert_eq!(r.get(DIR_COMMAND, "").unwrap(), Some(theirs));
}

#[test]
fn a_program_that_moved_keeps_the_first_record() {
    let (start, mut r, j) = (used(), used(), Journals::new());
    enable(&mut r, &j.file(), r"C:\Downloads\files.exe").unwrap();
    // Interrupted while moving: some values name the old place, some the new.
    r.left = Some(3);
    assert!(enable(&mut r, &j.file(), EXE).is_err());
    r.left = None;
    assert!(disable(&mut r, &j.file()).unwrap().left.is_empty());
    assert_eq!(r.holds(), start.holds());
}

#[test]
fn without_the_journal_the_marker_leads() {
    for spoil in [false, true] {
        let (mut r, j) = (Fake::default(), Journals::new());
        enable(&mut r, &j.file(), EXE).unwrap();
        if spoil {
            std::fs::write(j.file(), "{ half").unwrap();
            assert!(matches!(enable(&mut r, &j.file(), EXE), Err(Error::Journal(_))));
        } else {
            std::fs::remove_file(j.file()).unwrap();
        }
        let report = disable(&mut r, &j.file()).unwrap();
        assert_eq!((report.changed, report.left.len()), (true, 0));
        assert_eq!(r.holds(), Fake::default().holds());
        assert!(!j.file().exists());
    }
}

#[test]
fn switching_on_over_leftovers_does_not_record_them() {
    let (mut r, j) = (Fake::default(), Journals::new());
    enable(&mut r, &j.file(), EXE).unwrap();
    std::fs::remove_file(j.file()).unwrap();
    enable(&mut r, &j.file(), EXE).unwrap();
    disable(&mut r, &j.file()).unwrap();
    assert_eq!(r.holds(), Fake::default().holds());
}

#[test]
fn only_our_own_commands_look_like_ours() {
    assert!(our_shape(r#""C:\a b\files.exe" "%1""#));
    assert!(our_shape(r#""C:\a\Files.EXE" --this-pc"#));
    assert!(!our_shape(r#""C:\Files\Files.App.Launcher.exe" "%1""#));
    assert!(!our_shape("explorer.exe"));
}
