//! Names for new and renamed things, by the rules of Windows.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    /// Nothing, or only spaces.
    Empty,
    /// The first character that no name may hold.
    Forbidden(char),
    /// A name Windows keeps for a device, with or without an extension.
    Reserved,
    TrailingDotOrSpace,
    /// More than 255 UTF-16 units.
    TooLong,
}

const LONGEST: usize = 255;

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") {
        return true;
    }
    let Some(port) = stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")) else { return false };
    let mut c = port.chars();
    matches!((c.next(), c.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
}

/// Whether a file or folder can be given this name.
pub fn check(name: &str) -> Result<(), Invalid> {
    if name.trim().is_empty() {
        return Err(Invalid::Empty);
    }
    if let Some(c) = name.chars().find(|&c| c < ' ' || r#"<>:"/\|?*"#.contains(c)) {
        return Err(Invalid::Forbidden(c));
    }
    if name.ends_with(['.', ' ']) {
        return Err(Invalid::TrailingDotOrSpace);
    }
    if is_device(name) {
        return Err(Invalid::Reserved);
    }
    if utf16_len(name) > LONGEST {
        return Err(Invalid::TooLong);
    }
    Ok(())
}

/// Where the extension starts, in bytes: the whole length for a folder, for `.gitignore` and for a name without a dot.
fn stem_end(name: &str, is_dir: bool) -> usize {
    match name.rfind('.') {
        Some(i) if i > 0 && !is_dir => i,
        _ => name.len(),
    }
}

/// How many characters (not bytes, not UTF-16 units; the count a text field uses) to select when renaming: all but the extension.
pub fn stem_len(name: &str, is_dir: bool) -> usize {
    name[..stem_end(name, is_dir)].chars().count()
}

/// The first of `wanted`, "x (2).txt", "x (3).txt" … that does not exist yet, with the stem cut short if the number would make the name
/// too long. `exists` must ignore case as the disk does. `None` if ten thousand are taken.
pub fn free_name(wanted: &str, is_dir: bool, exists: impl Fn(&str) -> bool) -> Option<String> {
    if !exists(wanted) {
        return Some(wanted.to_string());
    }
    let (mut stem, mut ext) = wanted.split_at(stem_end(wanted, is_dir));
    // An "extension" that leaves no room for a number is just part of the name.
    if utf16_len(ext) > LONGEST / 2 {
        (stem, ext) = (wanted, "");
    }
    (2..=10_000)
        .map(|n| {
            let tail = format!(" ({n}){ext}");
            let mut room = LONGEST.saturating_sub(utf16_len(&tail));
            let head: String = stem
                .chars()
                .take_while(|c| {
                    let fits = c.len_utf16() <= room;
                    if fits {
                        room -= c.len_utf16();
                    }
                    fits
                })
                .collect();
            head + &tail
        })
        .find(|name| !exists(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_names_pass() {
        for name in ["a", "Báo cáo (2).docx", ".gitignore", "📷", "console.log", "com10", "COM", "nulls.txt", " lead", &"a".repeat(255)] {
            assert_eq!(check(name), Ok(()), "{name}");
        }
    }
    #[test]
    fn each_fault_has_its_reason() {
        assert_eq!(check(""), Err(Invalid::Empty));
        assert_eq!(check("   "), Err(Invalid::Empty));
        for c in r#"<>:"/\|?*"#.chars().chain(['\0', '\t', '\n']) {
            assert_eq!(check(&format!("a{c}b")), Err(Invalid::Forbidden(c)));
        }
        for name in ["a.", "a ", ".", ".."] {
            assert_eq!(check(name), Err(Invalid::TrailingDotOrSpace), "{name}");
        }
        for name in ["CON", "nul", "Aux.txt", "com1.tar.gz", "LPT9", "COM¹", "prn .log", "conin$"] {
            assert_eq!(check(name), Err(Invalid::Reserved), "{name}");
        }
    }
    #[test]
    fn length_is_counted_in_utf16() {
        assert_eq!(check(&"a".repeat(256)), Err(Invalid::TooLong));
        assert_eq!(check(&"📷".repeat(127)), Ok(()));
        assert_eq!(check(&"📷".repeat(128)), Err(Invalid::TooLong));
    }
    #[test]
    fn rename_selects_all_but_the_extension() {
        assert_eq!(stem_len("photo.jpg", false), 5);
        assert_eq!(stem_len("a.tar.gz", false), 5);
        assert_eq!(stem_len(".gitignore", false), 10);
        assert_eq!(stem_len("v1.2", true), 4);
        assert_eq!(stem_len("Ảnh 📷.png", false), 5);
        assert_eq!(stem_len("", false), 0);
    }
    #[test]
    fn a_taken_name_gets_the_first_free_number() {
        let taken = ["x.txt", "x (2).txt", "v1.2", ".env"];
        let exists = |n: &str| taken.contains(&n);
        assert_eq!(free_name("y.txt", false, exists).unwrap(), "y.txt");
        assert_eq!(free_name("x.txt", false, exists).unwrap(), "x (3).txt");
        assert_eq!(free_name("v1.2", true, exists).unwrap(), "v1.2 (2)");
        assert_eq!(free_name(".env", false, exists).unwrap(), ".env (2)");
        assert_eq!(free_name("x", false, |_| true), None);
    }
    #[test]
    fn a_numbered_name_still_fits() {
        for long in [format!("{}.txt", "a".repeat(251)), "📷".repeat(127), format!("a.{}", "b".repeat(253))] {
            let got = free_name(&long, false, |n| n == long).unwrap();
            assert_eq!(check(&got), Ok(()), "{got}");
            assert!(got.contains(" (2)"));
        }
    }
}
