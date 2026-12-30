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

/// Both parts, one after the other, as `--make-default` does.
fn wanted(exe: &str) -> Vec<Wanted> {
    Part::ALL.into_iter().flat_map(|p| super::wanted(p, exe)).collect()
}
fn enable(r: &mut Fake, j: &Journals, exe: &str) -> Result<(), Error> {
    Part::ALL.into_iter().try_for_each(|p| super::enable(p, r, &j.of(p), exe))
}
fn disable(r: &mut Fake, j: &Journals) -> Result<Report, Error> {
    let mut all = Report::default();
    for p in Part::ALL {
        all.add(super::disable(p, r, &j.of(p))?);
    }
    Ok(all)
}
fn status(r: &Fake, j: &Journals, exe: &str) -> Status {
    Status::both(Part::ALL.map(|p| super::status(p, r, &j.of(p), exe).unwrap()))
}

struct Journals(PathBuf);
impl Journals {
    fn new() -> Journals {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("takeover-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
        std::fs::create_dir_all(&p).unwrap();
        Journals(p)
    }
    fn of(&self, p: Part) -> PathBuf {
        self.0.join(p.journal())
    }
    fn saved(&self) -> Vec<Option<Vec<u8>>> {
        Part::ALL.iter().map(|p| std::fs::read(self.of(*p)).ok()).collect()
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
        assert_eq!(status(&r, &j, EXE), Status::Off);
        enable(&mut r, &j, EXE).unwrap();
        assert_eq!(status(&r, &j, EXE), Status::On);
        // Twice is the same as once.
        let saved = j.saved();
        enable(&mut r, &j, EXE).unwrap();
        assert_eq!(j.saved(), saved);
        let report = disable(&mut r, &j).unwrap();
        assert_eq!((report.changed, report.left), (true, vec![]));
        assert_eq!(r.holds(), start.holds());
        assert_eq!(j.saved(), [None, None]);
        assert_eq!(disable(&mut r, &j).unwrap(), Report::default());
    }
}

#[test]
fn interrupted_anywhere_it_can_be_undone_or_finished() {
    for start in [Fake::default(), used()] {
        let mut full = start.clone();
        let j = Journals::new();
        enable(&mut full, &j, EXE).unwrap();
        for n in 0..wanted(EXE).len() as u32 {
            for finish in [false, true] {
                let (mut r, j) = (start.clone(), Journals::new());
                r.left = Some(n);
                assert!(enable(&mut r, &j, EXE).is_err());
                r.left = None;
                if finish {
                    enable(&mut r, &j, EXE).unwrap();
                    assert_eq!(r.holds(), full.holds(), "after {n}");
                }
                assert!(disable(&mut r, &j).unwrap().left.is_empty(), "after {n}");
                assert_eq!(r.holds(), start.holds(), "after {n}");
            }
        }
        // And while switching off.
        for n in 0..30 {
            let (mut r, j) = (start.clone(), Journals::new());
            enable(&mut r, &j, EXE).unwrap();
            r.left = Some(n);
            let first = disable(&mut r, &j);
            r.left = None;
            if first.is_err() {
                assert_ne!(j.saved(), [None, None]);
                disable(&mut r, &j).unwrap();
            }
            assert_eq!(r.holds(), start.holds(), "after {n}");
        }
    }
}

#[test]
fn what_somebody_else_changed_is_left_alone() {
    let (mut r, j) = (used(), Journals::new());
    enable(&mut r, &j, EXE).unwrap();
    let theirs = Value::text("\"D:\\new.exe\" \"%1\"");
    r.put(DIR_COMMAND, "", theirs.clone());
    let report = disable(&mut r, &j).unwrap();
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
    enable(&mut r, &j, EXE).unwrap();
    let theirs = Value::text("\"D:\\new.exe\" \"%1\"");
    r.put(DIR_COMMAND, "", theirs.clone());
    assert_eq!(status(&r, &j, EXE), Status::Partial);
    enable(&mut r, &j, EXE).unwrap();
    disable(&mut r, &j).unwrap();
    assert_eq!(r.get(DIR_COMMAND, "").unwrap(), Some(theirs));
}

#[test]
fn a_program_that_moved_keeps_the_first_record() {
    let (start, mut r, j) = (used(), used(), Journals::new());
    enable(&mut r, &j, r"C:\Downloads\files.exe").unwrap();
    // Interrupted while moving: some values name the old place, some the new.
    r.left = Some(3);
    assert!(enable(&mut r, &j, EXE).is_err());
    r.left = None;
    assert!(disable(&mut r, &j).unwrap().left.is_empty());
    assert_eq!(r.holds(), start.holds());
}

#[test]
fn from_a_program_of_its_own_to_the_one_with_everything() {
    const ALL: &str = r"C:\Users\Nguyễn\AppData\Local\Programs\WindowsShell\WindowsShell.exe";
    let (start, mut r, j) = (used(), used(), Journals::new());
    enable(&mut r, &j, EXE).unwrap();
    enable(&mut r, &j, ALL).unwrap();
    assert_eq!(status(&r, &j, ALL), Status::On);
    assert_eq!(r.get(DIR_COMMAND, "").unwrap(), Some(Value::text(&format!("\"{ALL}\" --files \"%1\""))));
    assert_eq!(super::win_e(&r).as_deref(), Some(ALL));
    // And back to the old one, should the new one not start.
    enable(&mut r, &j, EXE).unwrap();
    assert_eq!(super::win_e(&r).as_deref(), Some(EXE));
    assert!(disable(&mut r, &j).unwrap().left.is_empty());
    assert_eq!(r.holds(), start.holds());
}

#[test]
fn without_the_journal_the_marker_leads() {
    for spoil in [false, true] {
        let (mut r, j) = (Fake::default(), Journals::new());
        enable(&mut r, &j, EXE).unwrap();
        if spoil {
            Part::ALL.iter().for_each(|p| std::fs::write(j.of(*p), "{ half").unwrap());
            assert!(matches!(enable(&mut r, &j, EXE), Err(Error::Journal(_))));
        } else {
            Part::ALL.iter().for_each(|p| std::fs::remove_file(j.of(*p)).unwrap());
        }
        let report = disable(&mut r, &j).unwrap();
        assert_eq!((report.changed, report.left.len()), (true, 0));
        assert_eq!(r.holds(), Fake::default().holds());
        assert_eq!(j.saved(), [None, None]);
    }
}

#[test]
fn switching_on_over_leftovers_does_not_record_them() {
    let (mut r, j) = (Fake::default(), Journals::new());
    enable(&mut r, &j, EXE).unwrap();
    Part::ALL.iter().for_each(|p| std::fs::remove_file(j.of(*p)).unwrap());
    enable(&mut r, &j, EXE).unwrap();
    disable(&mut r, &j).unwrap();
    assert_eq!(r.holds(), Fake::default().holds());
}

#[test]
fn a_part_that_somebody_took_still_leads_to_us() {
    let (mut r, j) = (used(), Journals::new());
    enable(&mut r, &j, EXE).unwrap();
    r.put(DIR_COMMAND, "", Value::text("\"D:\\new.exe\" \"%1\""));
    assert!(leads_to(Part::Folders, &r, EXE).unwrap());
    r.put(r"Drive\shell\open\command", "", Value::text("\"D:\\new.exe\" \"%1\""));
    assert!(!leads_to(Part::Folders, &r, EXE).unwrap());
    assert!(leads_to(Part::WinE, &r, EXE).unwrap() && !leads_to(Part::WinE, &r, r"C:\else\files.exe").unwrap());
}

#[test]
fn only_our_own_commands_look_like_ours() {
    assert!(our_shape(r#""C:\a b\files.exe" "%1""#));
    assert!(our_shape(r#""C:\a\Files.EXE" --this-pc"#));
    assert!(our_shape(r#""C:\a b\WindowsShell.exe" --files "%1""#));
    assert!(our_shape(r#""C:\a\WindowsShell.exe" --files --this-pc"#));
    assert!(!our_shape(r#""C:\a\WindowsShell.exe" "%1""#));
    assert!(!our_shape(r#""C:\Files\Files.App.Launcher.exe" "%1""#));
    assert!(!our_shape("explorer.exe"));
}

#[test]
fn win_e_goes_by_itself() {
    let (start, mut r, j) = (used(), used(), Journals::new());
    let one = |p: Part, r: &Fake| super::status(p, r, &j.of(p), EXE).unwrap();
    super::enable(Part::WinE, &mut r, &j.of(Part::WinE), EXE).unwrap();
    assert_eq!((one(Part::WinE, &r), one(Part::Folders, &r)), (Status::On, Status::Off));
    assert_eq!(r.get(DIR_COMMAND, "").unwrap(), start.get(DIR_COMMAND, "").unwrap());
    assert_eq!(super::win_e(&r).as_deref(), Some(EXE));
    let alone = r.clone();
    // Folders come and go beside it.
    super::enable(Part::Folders, &mut r, &j.of(Part::Folders), EXE).unwrap();
    assert_eq!(status(&r, &j, EXE), Status::On);
    super::disable(Part::Folders, &mut r, &j.of(Part::Folders)).unwrap();
    assert_eq!(r.holds(), alone.holds());
    assert_eq!(status(&r, &j, EXE), Status::Partial);
    super::disable(Part::WinE, &mut r, &j.of(Part::WinE)).unwrap();
    assert_eq!(super::win_e(&r), None);
    assert_eq!(r.holds(), start.holds());
}
