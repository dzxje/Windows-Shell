//! The real registry, in a key of the test's own. Never the classes of the user.
#![cfg(windows)]
use takeover::{disable, enable, status, wanted, Part, Registry, Status, Value, WinRegistry};
use windows::core::HSTRING;
use windows::Win32::System::Registry::{RegDeleteKeyW, RegDeleteTreeW, HKEY_CURRENT_USER};

const TOP: &str = r"Software\WindowsShellTest";

struct Scratch {
    key: String,
    dir: std::path::PathBuf,
}
impl Drop for Scratch {
    fn drop(&mut self) {
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&self.key));
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(&self.key));
            // Only goes if no other test is still in it.
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(TOP));
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
fn scratch(what: &str) -> Scratch {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let name = format!("{what}-{}-{nanos}", std::process::id());
    Scratch { key: format!(r"{TOP}\{name}"), dir: std::env::temp_dir().join(format!("takeover-{name}")) }
}

#[test]
fn on_and_off_in_the_real_registry() {
    let s = scratch("onoff");
    let mut r = WinRegistry::new(&s.key);
    let journal = |p: Part| s.dir.join(p.journal());
    // Another program's traces, with a type that is not text.
    let number = Value { kind: 4, data: vec![7, 0, 0, 0] };
    let expand = Value { kind: 2, data: Value::text("%x%").data };
    r.set(r"Directory\shell\open\command", "Other", &number).unwrap();
    r.set(r"Directory\shell", "", &expand).unwrap();

    for p in Part::ALL {
        enable(p, &mut r, &journal(p), r"C:\x\files.exe").unwrap();
        assert_eq!(status(p, &r, &journal(p), r"C:\x\files.exe").unwrap(), Status::On);
    }
    for w in Part::ALL.into_iter().flat_map(|p| wanted(p, r"C:\x\files.exe")) {
        assert_eq!(r.get(&w.key, &w.name).unwrap(), Some(w.value));
    }
    for p in Part::ALL {
        assert!(disable(p, &mut r, &journal(p)).unwrap().left.is_empty());
        assert!(!journal(p).exists());
    }

    assert_eq!(r.get(r"Directory\shell", "").unwrap(), Some(expand));
    assert_eq!(r.get(r"Directory\shell\open\command", "Other").unwrap(), Some(number));
    assert_eq!(r.get(r"Directory\shell\open\command", "").unwrap(), None);
    assert!(!r.key_exists("Drive").unwrap());
    assert!(!r.key_exists("CLSID").unwrap());
}
