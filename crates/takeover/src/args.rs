//! What Tệp is asked to open: by a person, a shortcut, or the verbs written while it is the default.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Open {
    /// Nothing was named: the usual folder.
    Usual,
    ThisPc,
    /// A folder or a drive, as given. Variables and relative paths are still in it.
    Folder(String),
    /// The folder of something, with that thing selected.
    Select(String),
    /// A place that is File Explorer's business (`shell:`, `::{…}`, search results, its own switches): the command line for it.
    Explorer(String),
}

/// The class of "This PC".
const THIS_PC: &str = "::{20d04fe0-3aea-1069-a2d8-08002b30309d}";

/// `"C:\"` on a command line arrives as `C:"`, since `\"` means a quote there.
fn tidy(arg: &str) -> &str {
    arg.trim().trim_matches('"')
}

/// A name with a scheme (`shell:`, `search-ms:`) or a class (`::{…}`) rather than a path.
fn special(arg: &str) -> bool {
    if arg.starts_with("::") || arg.contains("::{") {
        return true;
    }
    // One letter before the colon is a drive.
    arg.split_once(':').is_some_and(|(scheme, _)| scheme.len() > 1 && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "-+.".contains(c)))
}

fn quoted(arg: &str) -> String {
    if arg.contains(' ') && !arg.contains('"') {
        format!("\"{arg}\"")
    } else {
        arg.to_string()
    }
}

/// What follows `--files`, which may still be in front.
pub fn parse(args: &[String]) -> Open {
    let args = if args.first().is_some_and(|a| a == "--files") { &args[1..] } else { args };
    let Some(first) = args.first() else { return Open::Usual };
    let lower = first.to_ascii_lowercase();
    if lower == "--this-pc" || lower == THIS_PC {
        return Open::ThisPc;
    }
    if lower.starts_with("/select,") {
        // The path may have been split at its spaces.
        let rest = args.join(" ");
        let path = tidy(&rest["/select,".len()..]);
        return if path.is_empty() { Open::ThisPc } else { Open::Select(path.to_string()) };
    }
    let switches = ["/e,", "/n,", "/root,", "/separate"];
    if switches.iter().any(|s| lower.starts_with(s)) || special(tidy(first)) {
        return Open::Explorer(args.iter().map(|a| quoted(a)).collect::<Vec<_>>().join(" "));
    }
    match tidy(first) {
        "" => Open::Usual,
        path => Open::Folder(path.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(args: &[&str]) -> Open {
        parse(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    }
    #[test]
    fn folders_and_drives() {
        assert_eq!(p(&[]), Open::Usual);
        assert_eq!(p(&[r#"C:""#]), Open::Folder("C:".into()));
        assert_eq!(p(&[r"C:\a b"]), Open::Folder(r"C:\a b".into()));
        assert_eq!(p(&[r"\\server\share"]), Open::Folder(r"\\server\share".into()));
        assert_eq!(p(&[r"..\x"]), Open::Folder(r"..\x".into()));
        assert_eq!(p(&["--this-pc"]), Open::ThisPc);
        assert_eq!(p(&["--files"]), Open::Usual);
        assert_eq!(p(&["--files", r"C:\a b"]), Open::Folder(r"C:\a b".into()));
        assert_eq!(p(&["--files", "--this-pc"]), Open::ThisPc);
        assert_eq!(p(&["::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"]), Open::ThisPc);
    }
    #[test]
    fn selecting() {
        assert_eq!(p(&[r"/select,C:\a\b.txt"]), Open::Select(r"C:\a\b.txt".into()));
        assert_eq!(p(&["/select,", r"C:\My", "Files"]), Open::Select(r"C:\My Files".into()));
        assert_eq!(p(&["/SELECT,"]), Open::ThisPc);
    }
    #[test]
    fn special_places_stay_with_explorer() {
        for a in ["shell:RecycleBinFolder", "::{26EE0668-A00A-44D7-9371-BEB064C98683}", r"shell:::{645FF040-5081-101B-9F08-00AA002F954E}", "search-ms:query=a", "ms-settings:display", "/e,"] {
            assert_eq!(p(&[a]), Open::Explorer(a.into()), "{a}");
        }
        assert_eq!(p(&["search-ms:query=a b"]), Open::Explorer("\"search-ms:query=a b\"".into()));
        assert_eq!(p(&["/e,", r"C:\a b"]), Open::Explorer("/e, \"C:\\a b\"".into()));
    }
}
