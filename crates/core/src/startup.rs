//! What starts with Windows, and how often the shell itself may start again.

/// Task Manager's word on an entry: an odd first byte is "off", and none at all is "on".
pub fn allowed(word: Option<&[u8]>) -> bool {
    word.and_then(|w| w.first()).is_none_or(|b| b & 1 == 0)
}

/// The program of a command and its options. Without quotes the name may have spaces in it, so the shortest that is a file counts, as
/// Windows itself does it; if none is, everything up to the first space.
pub fn split(command: &str, is_file: impl Fn(&str) -> bool) -> (String, String) {
    let c = command.trim();
    if let Some(rest) = c.strip_prefix('"') {
        let (file, options) = rest.split_once('"').unwrap_or((rest, ""));
        return (file.to_string(), options.trim().to_string());
    }
    let ends = || c.match_indices(' ').map(|(i, _)| i).chain([c.len()]);
    let there = ends().find(|i| is_file(&c[..*i]) || is_file(&format!("{}.exe", &c[..*i])));
    let end = there.or_else(|| ends().next()).unwrap_or(c.len());
    (c[..end].to_string(), c[end..].trim().to_string())
}

/// The name of an entry that runs only once: whether it is to be deleted only afterwards.
pub fn after(name: &str) -> bool {
    name.trim_start_matches('*').starts_with('!')
}

/// So many starts within so many seconds are too many: then it does not work, and Explorer takes over again.
const TIMES: usize = 3;
const WITHIN: i64 = 120;
/// The starts so far, one line each, in seconds.
pub fn starts(text: &str) -> Vec<i64> {
    text.lines().filter_map(|l| l.trim().parse().ok()).collect()
}
/// Adds one, and drops what no longer matters. A clock that was set back does not count against us.
pub fn started(text: &str, now: i64) -> String {
    let near = starts(text).into_iter().filter(|t| (0..WITHIN).contains(&(now - t)));
    near.chain([now]).map(|t| format!("{t}\n")).collect()
}
/// Whether another start would only go round in circles.
pub fn hopeless(text: &str, now: i64) -> bool {
    starts(text).into_iter().filter(|t| (0..WITHIN).contains(&(now - t))).count() >= TIMES
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switched_off_entries() {
        assert!(allowed(None) && allowed(Some(&[])) && allowed(Some(&[2, 0, 0])) && allowed(Some(&[6])));
        assert!(!allowed(Some(&[3, 0, 0, 0, 1])) && !allowed(Some(&[1])));
    }
    #[test]
    fn commands_with_and_without_quotes() {
        let there = |p: &str| [r"C:\Program Files\A b\c.exe", r"C:\x.exe"].contains(&p);
        let go = |c: &str| split(c, there);
        let is = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(go(r#""C:\Program Files\A b\c.exe" --min "d e""#), is(r"C:\Program Files\A b\c.exe", r#"--min "d e""#));
        assert_eq!(go(r"C:\Program Files\A b\c.exe -x y"), is(r"C:\Program Files\A b\c.exe", "-x y"));
        assert_eq!(go(r"C:\Program Files\A b\c -x"), is(r"C:\Program Files\A b\c", "-x"));
        assert_eq!(go(r" C:\x.exe "), is(r"C:\x.exe", ""));
        assert_eq!(go("rundll32.exe a.dll,Go now"), is("rundll32.exe", "a.dll,Go now"));
        assert_eq!(go("ứng dụng.exe a"), is("ứng", "dụng.exe a"));
        assert_eq!(go(r#""C:\x.exe"#), is(r"C:\x.exe", ""));
        assert_eq!(go(""), is("", ""));
    }
    #[test]
    fn those_that_run_once() {
        assert!(after("!Setup") && after("*!Setup") && !after("Setup") && !after("*Setup"));
    }
    #[test]
    fn three_falls_in_two_minutes_are_enough() {
        let mut t = String::new();
        for now in [1000, 1010, 1020] {
            assert!(!hopeless(&t, now));
            t = started(&t, now);
        }
        assert!(hopeless(&t, 1030) && hopeless(&t, 1119));
        assert!(!hopeless(&t, 1121), "the first one is long ago");
        assert_eq!(started(&t, 5000), "5000\n");
        assert!(!hopeless(&t, 500), "the clock was set back");
        assert!(!hopeless("rubbish\n\n-", 0));
    }
}
