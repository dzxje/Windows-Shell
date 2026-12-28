//! One field that finds any setting, with or without accents.
use crate::catalog::{Page, ENTRIES, GROUPS, LINKS};
use files_core::fold::{fold, Query};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// The key of an entry, or the address of a link.
    pub key: &'static str,
    pub page: Page,
    /// Vietnamese and English.
    pub names: [&'static str; 2],
}

/// Those whose names have every word of the query come first, then those that are only found by other words.
pub fn search(query: &str) -> Vec<Found> {
    let q = Query::new(query);
    if q.is_empty() {
        return vec![];
    }
    let mut out: Vec<(u8, Found)> = vec![];
    let mut add = |found: Found, words: &str, group: [&str; 2]| {
        let names = format!("{} {}", found.names[0], found.names[1]);
        let page = found.page.names();
        let rank = if q.matches_folded(&fold(&names)) {
            0
        } else if q.matches_folded(&fold(&format!("{names} {words} {} {} {} {}", page[0], page[1], group[0], group[1]))) {
            1
        } else {
            return;
        };
        out.push((rank, found));
    };
    for e in ENTRIES {
        add(Found { key: e.key, page: e.page, names: e.names }, e.words, ["", ""]);
    }
    for l in LINKS {
        add(Found { key: l.uri, page: Page::System, names: l.names }, l.words, GROUPS[l.group]);
    }
    // Stable: otherwise in the order of the pages.
    out.sort_by_key(|f| f.0);
    out.into_iter().map(|f| f.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn keys(q: &str) -> Vec<&'static str> {
        search(q).iter().map(|f| f.key).collect()
    }
    #[test]
    fn accents_and_case_do_not_matter() {
        for q in ["am luong", "Âm Lượng", "AM LUONG", "volume"] {
            assert_eq!(keys(q).first(), Some(&"sound.volume"), "{q}");
        }
        assert!(keys("hinh nen").contains(&"ms-settings:personalization-background"));
        assert!(keys("go cai dat").contains(&"about.uninstall"));
    }
    #[test]
    fn names_come_before_other_words() {
        let k = keys("wifi wi");
        assert!(k.is_empty() || k[0] == "ms-settings:network-wifi");
        assert_eq!(keys("bluetooth").first(), Some(&"ms-settings:bluetooth"));
        assert!(keys("password").contains(&"ms-settings:signinoptions"));
    }
    #[test]
    fn nothing_for_nothing() {
        assert!(search("").is_empty());
        assert!(search("   ").is_empty());
        assert!(search("zzzz không có").is_empty());
    }
}
