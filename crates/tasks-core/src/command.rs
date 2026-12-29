//! What was typed to be started, taken apart into the program and what it is given.

/// The program and the rest. A path with spaces may stand without quotes, so the shortest beginning that `exists` counts;
/// without one it is the first word.
pub fn split(typed: &str, exists: &dyn Fn(&str) -> bool) -> (String, String) {
    let s = typed.trim();
    if let Some(rest) = s.strip_prefix('"') {
        let (file, args) = rest.split_once('"').unwrap_or((rest, ""));
        return (file.trim().to_string(), args.trim().to_string());
    }
    if exists(s) {
        return (s.to_string(), String::new());
    }
    // Only a path can have spaces; `notepad a b` is no file name.
    if s.contains(['\\', '/']) {
        for (at, _) in s.match_indices(' ') {
            let file = &s[..at];
            if exists(file) || exists(&format!("{file}.exe")) {
                return (file.to_string(), s[at..].trim().to_string());
            }
        }
    }
    let (file, args) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    (file.to_string(), args.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_and_what_it_is_given() {
        let there = |p: &str| [r"C:\Program Files\A\a.exe", r"C:\My Folder"].contains(&p);
        let s = |t: &str| split(t, &there);
        let is = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(s("  notepad  C:\\a b.txt "), is("notepad", r"C:\a b.txt"));
        assert_eq!(s(r#""C:\x y\z.exe" -a "b c""#), is(r"C:\x y\z.exe", r#"-a "b c""#));
        assert_eq!(s(r"C:\Program Files\A\a.exe /q"), is(r"C:\Program Files\A\a.exe", "/q"));
        assert_eq!(s(r"C:\Program Files\A\a /q"), is(r"C:\Program Files\A\a", "/q"));
        assert_eq!(s(r"C:\My Folder"), is(r"C:\My Folder", ""));
        assert_eq!(s("\"open"), is("open", ""));
        assert_eq!(s(""), is("", ""));
    }
}
