//! The switch for being the shell, in a registry of its own. A process of its own, too: the key is replaced for all its threads.
#![cfg(windows)]
use smooth_platform::own::*;
use smooth_platform::{one, util};
use windows::core::*;
use windows::Win32::System::Registry::*;

const WINLOGON: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon";

/// Everything of the user's registry goes to a key of the test for as long as this lives, in this process alone.
struct Private(HKEY, HSTRING);
impl Private {
    fn new() -> Private {
        unsafe {
            let path = HSTRING::from(format!(r"Software\WindowsShellTest-{}", std::process::id()));
            let mut k = HKEY::default();
            RegCreateKeyExW(HKEY_CURRENT_USER, &path, None, None, REG_OPTION_NON_VOLATILE, KEY_ALL_ACCESS, None, &mut k, None).ok().unwrap();
            RegOverridePredefKey(HKEY_CURRENT_USER, Some(k)).ok().unwrap();
            Private(k, path)
        }
    }
}
impl Drop for Private {
    fn drop(&mut self) {
        unsafe {
            let _ = RegOverridePredefKey(HKEY_CURRENT_USER, None);
            let _ = RegCloseKey(self.0);
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &self.1);
        }
    }
}
/// The one test that writes the switch. Never into the real registry: without the key of its own it does not get there.
#[test]
fn the_switch_and_what_starts() {
    let dir = std::env::temp_dir().join(format!("own shell {}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join(one::EXE);
    std::fs::write(&exe, "not a program").unwrap();
    // The note about starts belongs to the data folder.
    std::env::set_var("BARELY_HOME", &dir);
    {
        let _own = Private::new();
        let set = |v: &str| util::reg_set_text(HKEY_CURRENT_USER, WINLOGON, "Shell", v).unwrap();
        assert!(!is_on());
        turn_on(&exe).unwrap();
        let entry = util::reg_text(HKEY_CURRENT_USER, WINLOGON, "Shell").unwrap();
        assert!(is_on() && entry.ends_with(" --shell"), "{entry}");
        turn_off();
        assert_eq!(util::reg_text(HKEY_CURRENT_USER, WINLOGON, "Shell"), None);
        // The short name counts too, and somebody else's shell is left alone.
        set("\"C:\\X\\WINDOW~1.EXE\" --shell");
        assert!(is_on());
        turn_off();
        assert!(!is_on());
        set("other.exe");
        assert!(turn_on(&exe).is_err());
        turn_off();
        assert_eq!(util::reg_text(HKEY_CURRENT_USER, WINLOGON, "Shell").as_deref(), Some("other.exe"));
        // Never what Task Manager has switched off or what is our own, and only once after signing in.
        util::reg_set_text(HKEY_CURRENT_USER, one::RUN_KEY, "Test one", r"C:\t\one.exe --a").unwrap();
        util::reg_set_text(HKEY_CURRENT_USER, one::RUN_KEY, "Windows Shell", &format!("\"{}\"", exe.display())).unwrap();
        let mine: Vec<Item> = programs().into_iter().filter(|i| matches!(i, Item::Command(c) if c.contains("one.exe") || c.contains(one::EXE))).collect();
        assert_eq!(mine, [Item::Command(r"C:\t\one.exe --a".into())]);
        // Last, since it makes keys that go with the session, and nothing that stays can be made below those.
        assert!(first() && !first());
        assert!([may_start(), may_start(), may_start()] == [true; 3] && !may_start(), "the fourth in two minutes is one too many");
        settled();
        assert!(may_start());
    }
    std::env::remove_var("BARELY_HOME");
    let _ = std::fs::remove_dir_all(dir);
}
