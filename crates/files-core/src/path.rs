//! Where a tab is, and Windows paths handled as text. A tidy folder path has backslashes and no trailing one, except `C:\`.
use crate::text::Lang;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// A folder, by its tidy path.
    Dir(String),
    /// "This PC": the list of drives.
    Drives,
    /// The Recycle Bin.
    Bin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub place: Place,
}

/// Splits a tidy path into its root (`C:\` or `\\server\share`) and what follows.
fn split(path: &str) -> Option<(&str, &str)> {
    let b = path.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
        return Some(path.split_at(3));
    }
    let rest = path.strip_prefix(r"\\")?;
    let (server, after) = rest.split_once('\\')?;
    let share = after.split('\\').next().unwrap_or("");
    if server.is_empty() || matches!(server, "?" | ".") || share.is_empty() {
        return None;
    }
    let end = 2 + server.len() + 1 + share.len();
    Some((&path[..end], path[end..].trim_start_matches('\\')))
}

/// The folder above, `None` at a drive or a share.
pub fn parent(path: &str) -> Option<String> {
    let (root, rest) = split(path)?;
    let rest = rest.trim_end_matches('\\');
    if rest.is_empty() {
        return None;
    }
    Some(match rest.rfind('\\') {
        Some(i) => join(root, &rest[..i]),
        None => root.to_string(),
    })
}

/// The last part of a path: the folder's own name, `C:` for a drive, `\\server\share` for a share.
pub fn name(path: &str) -> &str {
    match split(path) {
        Some((root, rest)) if rest.trim_end_matches('\\').is_empty() => root.trim_end_matches('\\'),
        _ => path.trim_end_matches('\\').rsplit('\\').next().unwrap_or(path),
    }
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else if dir.ends_with('\\') {
        format!("{dir}{name}")
    } else {
        format!(r"{dir}\{name}")
    }
}

/// Takes the `\\?\` prefix off again.
pub fn plain(path: &str) -> String {
    if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else {
        path.strip_prefix(r"\\?\").unwrap_or(path).to_string()
    }
}

/// The form that may be longer than 260 characters, `\\?\…`. Only for tidy paths: Windows takes such a path exactly as written.
/// Anything that is not a full path comes back unchanged.
pub fn long(path: &str) -> String {
    if path.starts_with(r"\\?\") || split(path).is_none() {
        path.to_string()
    } else if let Some(unc) = path.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{unc}")
    } else {
        format!(r"\\?\{path}")
    }
}

/// Whether two paths name the same place to Windows: case, the kind of slash, a trailing slash and the long prefix do not matter.
/// Accents do.
pub fn same(a: &str, b: &str) -> bool {
    let tidy = |p: &str| plain(&p.replace('/', r"\")).trim_end_matches('\\').chars().flat_map(char::to_uppercase).collect::<String>();
    tidy(a) == tidy(b)
}

/// `%NAME%` replaced by what `var` says. An unknown name stays as typed.
fn expand(input: &str, var: &impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => match var(&after[..end]).filter(|_| end > 0) {
                Some(value) => {
                    out.push_str(&value);
                    rest = &after[end + 1..];
                }
                None => {
                    // The closing sign may open the next name.
                    out.push('%');
                    out.push_str(&after[..end]);
                    rest = &after[end..];
                }
            },
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

/// Follows the parts of a path from a root, taking `.` and `..` for what they mean. `..` cannot leave the root.
fn walk(root: &str, parts: &str) -> Option<String> {
    let mut stack: Vec<&str> = Vec::new();
    for part in parts.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            _ if part.chars().any(|c| c < ' ' || r#"<>:"|?*"#.contains(c)) => return None,
            _ => stack.push(part),
        }
    }
    Some(if stack.is_empty() { root.to_string() } else { join(root, &stack.join(r"\")) })
}

/// What was typed into the address bar, as a place. Takes quotes, either slash, `.` and `..`, `~` (the variable `USERPROFILE`),
/// `%VAR%`, a drive letter alone, and paths relative to where the person is. `None` when it cannot be a folder. It does not look at
/// the disk, so the folder may still not exist.
pub fn normalize(input: &str, current: &Place, var: impl Fn(&str) -> Option<String>) -> Option<Place> {
    let trimmed = input.trim().trim_matches('"').trim();
    let mut text = expand(trimmed, &var);
    if text == "~" || text.starts_with(r"~\") || text.starts_with("~/") {
        text = var("USERPROFILE")? + &text[1..];
    }
    // A variable may bring quotes of its own.
    let text = plain(&text.trim().trim_matches('"').replace('/', r"\"));
    if text.is_empty() {
        return None;
    }
    let b = text.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        let root = format!("{}:\\", b[0].to_ascii_uppercase() as char);
        return walk(&root, &text[2..]).map(Place::Dir);
    }
    if text.starts_with(r"\\") {
        let mut parts = text.split('\\').filter(|p| !p.is_empty());
        let (server, share) = (parts.next()?, parts.next()?);
        let bad = |p: &str| matches!(p, "." | ".." | "?") || p.chars().any(|c| c < ' ' || r#"<>:"|?*"#.contains(c));
        if bad(server) || bad(share) {
            return None;
        }
        let root = format!(r"\\{server}\{share}");
        return walk(&root, &parts.collect::<Vec<_>>().join(r"\")).map(Place::Dir);
    }
    let Place::Dir(here) = current else { return None };
    let (root, rest) = split(here)?;
    if text.starts_with('\\') {
        walk(root, &text).map(Place::Dir)
    } else {
        walk(root, &join(rest, &text)).map(Place::Dir)
    }
}

impl Place {
    /// What "up" leads to. A share has nothing above it.
    pub fn parent(&self) -> Option<Place> {
        match self {
            Place::Dir(p) => match parent(p) {
                Some(up) => Some(Place::Dir(up)),
                None => split(p).filter(|(root, _)| !root.starts_with('\\')).map(|_| Place::Drives),
            },
            Place::Bin => Some(Place::Drives),
            Place::Drives => None,
        }
    }
    /// Its name on a tab or a crumb.
    pub fn label(&self, lang: Lang) -> String {
        match (self, lang) {
            (Place::Dir(p), _) => name(p).to_string(),
            (Place::Drives, Lang::Vi) => "PC này".into(),
            (Place::Drives, Lang::En) => "This PC".into(),
            (Place::Bin, Lang::Vi) => "Thùng rác".into(),
            (Place::Bin, Lang::En) => "Recycle Bin".into(),
        }
    }
    /// The way here, from the top down, ending with this place. A path on a drive starts at "This PC", a network path at its share.
    pub fn crumbs(&self, lang: Lang) -> Vec<Crumb> {
        let mut out = Vec::new();
        let mut next = Some(self.clone());
        while let Some(place) = next {
            next = if place == Place::Bin { None } else { place.parent() };
            out.push(Crumb { label: place.label(lang), place });
        }
        out.reverse();
        out
    }
    /// The same place as Windows sees it, ignoring case.
    pub fn same(&self, other: &Place) -> bool {
        match (self, other) {
            (Place::Dir(a), Place::Dir(b)) => same(a, b),
            _ => self == other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(p: &str) -> Place {
        Place::Dir(p.into())
    }
    fn var(name: &str) -> Option<String> {
        match name {
            "USERPROFILE" => Some(r"C:\Users\an".into()),
            "TEMP" => Some(r"C:\Temp".into()),
            _ => None,
        }
    }
    fn typed(input: &str, current: &Place) -> Option<Place> {
        normalize(input, current, var)
    }

    #[test]
    fn up_goes_to_the_drives_and_stops_at_a_share() {
        assert_eq!(dir(r"C:\a\b").parent(), Some(dir(r"C:\a")));
        assert_eq!(dir(r"C:\a").parent(), Some(dir(r"C:\")));
        assert_eq!(dir(r"C:\").parent(), Some(Place::Drives));
        assert_eq!(Place::Drives.parent(), None);
        assert_eq!(dir(r"\\srv\share\x").parent(), Some(dir(r"\\srv\share")));
        assert_eq!(dir(r"\\srv\share").parent(), None);
        assert_eq!(dir(r"\\srv\share\").parent(), None);
        assert_eq!(dir("nonsense").parent(), None);
    }
    #[test]
    fn crumbs_lead_from_the_top_to_here() {
        let c = dir(r"C:\Ảnh\Tết").crumbs(Lang::Vi);
        assert_eq!(c.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["PC này", "C:", "Ảnh", "Tết"]);
        assert_eq!(c[2].place, dir(r"C:\Ảnh"));
        let c = dir(r"\\srv\share\x").crumbs(Lang::En);
        assert_eq!(c.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), [r"\\srv\share", "x"]);
        assert_eq!(Place::Drives.crumbs(Lang::En).len(), 1);
        assert_eq!(Place::Bin.crumbs(Lang::Vi), [Crumb { label: "Thùng rác".into(), place: Place::Bin }]);
    }
    #[test]
    fn typed_full_paths_are_tidied() {
        let here = Place::Drives;
        assert_eq!(typed(r#"  "c:/Users//an/"  "#, &here), Some(dir(r"C:\Users\an")));
        assert_eq!(typed("d:", &here), Some(dir(r"D:\")));
        assert_eq!(typed(r"C:\a\.\b\..\c", &here), Some(dir(r"C:\a\c")));
        assert_eq!(typed(r"C:\..\..", &here), Some(dir(r"C:\")));
        assert_eq!(typed(r"\\?\C:\a", &here), Some(dir(r"C:\a")));
        assert_eq!(typed(r"\\?\UNC\srv\share\a", &here), Some(dir(r"\\srv\share\a")));
        assert_eq!(typed("//srv/share/", &here), Some(dir(r"\\srv\share")));
        assert_eq!(typed(r"\\srv\share\a\..\..", &here), Some(dir(r"\\srv\share")));
    }
    #[test]
    fn home_and_variables_expand() {
        let here = Place::Drives;
        assert_eq!(typed("~", &here), Some(dir(r"C:\Users\an")));
        assert_eq!(typed("~/Desktop", &here), Some(dir(r"C:\Users\an\Desktop")));
        assert_eq!(typed(r"%TEMP%\x", &here), Some(dir(r"C:\Temp\x")));
        assert_eq!(typed(r"C:\100%\%NOPE%", &here), Some(dir(r"C:\100%\%NOPE%")));
        assert_eq!(typed(r"C:\50%%TEMP%", &here), None);
        assert_eq!(typed(r"C:\%%", &here), Some(dir(r"C:\%%")));
        assert_eq!(normalize("~", &here, |_| None), None);
    }
    #[test]
    fn relative_input_starts_where_the_person_is() {
        let here = dir(r"C:\a\b");
        assert_eq!(typed("c d", &here), Some(dir(r"C:\a\b\c d")));
        assert_eq!(typed("..", &here), Some(dir(r"C:\a")));
        assert_eq!(typed(".", &here), Some(here.clone()));
        assert_eq!(typed(r"\x", &here), Some(dir(r"C:\x")));
        assert_eq!(typed(r"\x", &dir(r"\\s\sh\y")), Some(dir(r"\\s\sh\x")));
        assert_eq!(typed("~tmp", &here), Some(dir(r"C:\a\b\~tmp")));
        assert_eq!(typed("x", &Place::Drives), None);
        assert_eq!(typed("x", &Place::Bin), None);
    }
    #[test]
    fn what_cannot_be_a_folder_is_refused() {
        let here = dir(r"C:\");
        for bad in ["", "   ", "\"\"", "a|b", "a?", r"C:\a:b", r"\\srv", r"\\", r"\\.\PhysicalDrive0", "http://x", "shell:startup"] {
            assert_eq!(typed(bad, &here), None, "{bad}");
        }
    }
    #[test]
    fn long_paths_and_comparing() {
        assert_eq!(long(r"C:\a"), r"\\?\C:\a");
        assert_eq!(long(r"\\s\sh\a"), r"\\?\UNC\s\sh\a");
        assert_eq!(long(r"\\?\C:\a"), r"\\?\C:\a");
        assert_eq!(long("a"), "a");
        assert_eq!(plain(&long(r"\\s\sh")), r"\\s\sh");
        assert!(same(r"C:\Ảnh\", "c:/ảnh"));
        assert!(same(r"\\?\C:\a", r"c:\A"));
        assert!(!same(r"C:\anh", r"C:\ảnh"));
        assert_eq!((join(r"C:\", "a"), join(r"C:\b", "a")), (r"C:\a".to_string(), r"C:\b\a".to_string()));
        assert_eq!((name(r"C:\"), name(r"C:\a\b"), name(r"\\s\sh")), ("C:", "b", r"\\s\sh"));
    }
}
