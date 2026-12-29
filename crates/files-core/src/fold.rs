//! Text as it is searched and sorted: lower case, without accents, so that "anh" finds "Ảnh".

/// Every accented lower-case letter, under the plain letter it folds to.
const ACCENTED: [(char, &str); 19] = [
    ('a', "àáâãäåāăąǎǟǡǻȁȃȧạảấầẩẫậắằẳẵặḁ"),
    ('c', "çćĉċčḉ"),
    ('d', "ďđḋḍḏḑḓ"),
    ('e', "èéêëēĕėęěȅȇȩẹẻẽếềểễệḕḗḙḛḝ"),
    ('g', "ĝğġģǧǵḡ"),
    ('h', "ĥħȟḣḥḧḩḫẖ"),
    ('i', "ìíîïĩīĭįıǐȉȋḭḯỉị"),
    ('j', "ĵǰ"),
    ('k', "ķǩḱḳḵ"),
    ('l', "ĺļľŀłḷḹḻḽ"),
    ('n', "ñńņňŉǹṅṇṉṋ"),
    ('o', "òóôõöøōŏőơǒǫǭǿȍȏȫȭȯȱọỏốồổỗộớờởỡợṍṏṑṓ"),
    ('r', "ŕŗřȑȓṙṛṝṟ"),
    ('s', "śŝşšșṡṣṥṧṩ"),
    ('t', "ţťŧțṫṭṯṱẗ"),
    ('u', "ùúûüũūŭůűųưǔǖǘǚǜȕȗụủứừửữựṳṵṷṹṻ"),
    ('w', "ŵẁẃẅẇẉẘ"),
    ('y', "ýÿŷȳẏẙỳỵỷỹ"),
    ('z', "źżžẑẓẕ"),
];

/// An accent written as a character of its own, after its letter.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

fn plain(c: char) -> char {
    if c.is_ascii() {
        return c;
    }
    ACCENTED.iter().find(|(_, all)| all.contains(c)).map_or(c, |&(base, _)| base)
}

/// Lower case without accents, whether they were typed as one character or two. đ becomes d.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
        } else {
            out.extend(c.to_lowercase().filter(|&l| !is_mark(l)).map(plain));
        }
    }
    out
}

/// `*` is any run of characters and `?` is one, over the whole text.
fn wildcard(text: &str, pattern: &str) -> bool {
    let (t, p): (Vec<char>, Vec<char>) = (text.chars().collect(), pattern.chars().collect());
    let (mut i, mut j) = (0, 0);
    // The last `*` seen, and how much of the text it has swallowed so far.
    let mut star: Option<(usize, usize)> = None;
    while i < t.len() {
        if j < p.len() && p[j] == '*' {
            star = Some((j, i));
            j += 1;
        } else if j < p.len() && (p[j] == '?' || p[j] == t[i]) {
            i += 1;
            j += 1;
        } else if let Some((at, eaten)) = star {
            star = Some((at, eaten + 1));
            i = eaten + 1;
            j = at + 1;
        } else {
            return false;
        }
    }
    p[j..].iter().all(|&c| c == '*')
}

/// A search, folded once and then tried on many names.
#[derive(Clone, Debug, Default)]
pub struct Query {
    words: Vec<String>,
}

impl Query {
    pub fn new(query: &str) -> Self {
        Self { words: fold(query).split_whitespace().map(str::to_string).collect() }
    }
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
    /// The same as `matches` for a name that has already been through `fold`.
    pub fn matches_folded(&self, folded: &str) -> bool {
        self.words.iter().all(|w| if w.contains(['*', '?']) { wildcard(folded, w) } else { folded.contains(w.as_str()) })
    }
    pub fn matches(&self, name: &str) -> bool {
        self.matches_folded(&fold(name))
    }
}

/// Whether every word of the query is in the name. A word with `*` or `?` has to fit the whole name. An empty query fits everything.
pub fn matches(name: &str, query: &str) -> bool {
    Query::new(query).matches(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vietnamese_folds_the_same_precomposed_or_combining() {
        assert_eq!(fold("Đường Đi ẢNH Tiếng Việt"), "duong di anh tieng viet");
        assert_eq!(fold("Tie\u{302}\u{301}ng Vie\u{323}\u{302}t"), "tieng viet");
        assert_eq!(fold("ắằẳẵặ ỨỪỬỮỰ ợ ỹ"), "aaaaa uuuuu o y");
        assert_eq!(fold("Crème Brûlée ñ Łódź İstanbul"), "creme brulee n lodz istanbul");
    }
    #[test]
    fn every_vietnamese_letter_folds_to_ascii() {
        for c in ('\u{1ea0}'..='\u{1ef9}').chain("ăâđêôơưĂÂĐÊÔƠƯàáãạảèéẹẻẽìíĩỉịòóõọỏùúũụủỳý".chars()) {
            assert!(fold(&c.to_string()).is_ascii(), "{c}");
        }
    }
    #[test]
    fn emoji_stay_and_a_lone_mark_vanishes() {
        assert_eq!(fold("📷 Ảnh 👨\u{200d}👩"), "📷 anh 👨\u{200d}👩");
        assert_eq!(fold("\u{301}"), "");
        assert_eq!(fold(""), "");
    }
    #[test]
    fn every_word_must_be_in_the_name() {
        assert!(matches("Báo cáo tháng 12.docx", "thang BAO"));
        assert!(!matches("Báo cáo tháng 12.docx", "bao nam"));
        assert!(matches("anything", "   "));
        assert!(matches("", ""));
        assert!(!matches("", "a"));
    }
    #[test]
    fn a_wildcard_word_fits_the_whole_name() {
        assert!(matches("Ảnh Tết.PNG", "*.png"));
        assert!(matches("Ảnh Tết.PNG", "anh* *t?t*"));
        assert!(!matches("Ảnh Tết.PNG", "t?t*"));
        assert!(!matches("a.png.bak", "*.png"));
        assert!(!matches("ab", "?"));
        assert!(matches("📷", "?"));
        assert!(matches("", "*"));
        assert!(matches("aXbXbc", "a*b*c"));
    }
    #[test]
    fn many_stars_on_a_long_name_finish() {
        assert!(!matches(&"a".repeat(5000), &format!("{}b", "*a".repeat(50))));
    }
}
