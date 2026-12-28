//! Decoding and encoding `Explorer\StartupApproved` values and Run command lines.

/// Whether a StartupApproved value leaves the entry enabled.
pub fn enabled(value: Option<&[u8]>) -> bool {
    match value {
        Some([first, ..]) => first & 1 == 0,
        _ => true,
    }
}

/// Builds the 12-byte StartupApproved value for `enabled` at FILETIME `now`.
pub fn approved(enabled: bool, now: u64) -> [u8; 12] {
    let mut out = [0; 12];
    if enabled {
        out[0] = 0x02;
    } else {
        out[0] = 0x03;
        out[4..].copy_from_slice(&now.to_le_bytes());
    }
    out
}

/// Extracts the program path from an expanded Run command line.
pub fn program(command: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    let s = command.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix('"') {
        let (inner, _) = rest.split_once('"')?;
        let inner = inner.trim();
        return (!inner.is_empty()).then(|| inner.to_owned());
    }
    // Windows probes unquoted paths at every blank boundary from shortest to longest.
    let mut prev_blank = false;
    for (i, c) in s.char_indices() {
        let blank = c.is_whitespace();
        let cut = blank && !prev_blank;
        prev_blank = blank;
        if !cut {
            continue;
        }
        if let Some(found) = probe(&s[..i], &exists) {
            return Some(found);
        }
    }
    probe(s, &exists)
}

fn probe(candidate: &str, exists: &impl Fn(&str) -> bool) -> Option<String> {
    if exists(candidate) {
        return Some(candidate.to_owned());
    }
    if candidate.as_bytes().last_chunk::<4>().is_some_and(|tail| tail.eq_ignore_ascii_case(b".exe")) {
        return None;
    }
    let with_exe = format!("{candidate}.exe");
    exists(&with_exe).then_some(with_exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enabled_from_bytes() {
        assert!(enabled(None));
        assert!(enabled(Some(&[])));
        assert!(enabled(Some(&[0x00])));
        assert!(enabled(Some(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])));
        assert!(enabled(Some(&[0x06, 0xff])));
        assert!(!enabled(Some(&[0x01])));
        assert!(!enabled(Some(&[0x03, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8])));
        assert!(!enabled(Some(&[0x07, 0x00])));
    }

    #[test]
    fn approved_layout() {
        let ts = 0x0102_0304_0506_0708_u64;
        assert_eq!(approved(true, ts), [0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(approved(false, ts), [0x03, 0, 0, 0, 0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01]);
        assert!(enabled(Some(&approved(true, ts))));
        assert!(!enabled(Some(&approved(false, ts))));
    }

    #[test]
    fn program_quoted() {
        let cmd = r#"  "C:\Program Files\App\app.exe" --flag "more"  "#;
        assert_eq!(program(cmd, |_| false).as_deref(), Some(r"C:\Program Files\App\app.exe"));
        assert_eq!(program(r#""""#, |_| true), None);
        assert_eq!(program(r#""   ""#, |_| true), None);
        assert_eq!(program(r#""C:\unclosed.exe"#, |_| true), None);
    }

    #[test]
    fn program_unquoted() {
        let cmd = r"C:\Program Files\My App\app.exe --minimized";
        assert_eq!(program(cmd, |p| p == r"C:\Program Files\My App\app.exe").as_deref(), Some(r"C:\Program Files\My App\app.exe"));

        let no_ext = r"C:\Program Files\My App\app --minimized";
        assert_eq!(program(no_ext, |p| p == r"C:\Program Files\My App\app.exe").as_deref(), Some(r"C:\Program Files\My App\app.exe"));

        assert_eq!(program(r"  C:\Tools\tool  ", |p| p == r"C:\Tools\tool.exe").as_deref(), Some(r"C:\Tools\tool.exe"));

        // Shortest matching prefix wins, matching Windows CreateProcess behavior.
        let ambig = r"C:\Program Files\App\app.exe";
        assert_eq!(program(ambig, |p| p == r"C:\Program.exe" || p == ambig).as_deref(), Some(r"C:\Program.exe"));

        let multi_space = r"C:\a  b\c.exe  --flag";
        assert_eq!(program(multi_space, |p| p == r"C:\a  b\c.exe").as_deref(), Some(r"C:\a  b\c.exe"));

        assert_eq!(program("   \t  ", |_| true), None);
        assert_eq!(program(r"C:\missing\app.exe --flag", |_| false), None);
    }
}
