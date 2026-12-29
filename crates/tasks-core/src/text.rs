//! Locale-aware formatting and diacritic-insensitive text matching.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    Vi,
    En,
}

/// Lower case with Vietnamese and common Latin diacritics removed.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        for lc in c.to_lowercase() {
            if !('\u{0300}'..='\u{036f}').contains(&lc) {
                out.push(strip_diacritic(lc));
            }
        }
    }
    out
}

fn strip_diacritic(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ạ' | 'ả' | 'ấ' | 'ầ' | 'ẩ' | 'ẫ' | 'ậ' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'đ' | 'ď' | 'ð' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ẹ' | 'ẻ' | 'ẽ' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ǐ' | 'ỉ' | 'ị' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ơ' | 'ǒ' | 'ọ' | 'ỏ' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' | 'ǔ' | 'ụ' | 'ủ' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' | 'ỳ' | 'ỵ' | 'ỷ' | 'ỹ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

/// Every folded word of `query` appears in at least one folded field.
pub fn matches(query: &str, fields: &[&str]) -> bool {
    let folded_query = fold(query);
    let mut words = folded_query.split_whitespace().peekable();
    if words.peek().is_none() {
        return true;
    }
    let folded_fields: Vec<String> = fields.iter().copied().map(fold).collect();
    words.all(|word| folded_fields.iter().any(|field| field.contains(word)))
}

fn one_decimal(v: f64, lang: Lang) -> String {
    let s = format!("{v:.1}");
    match lang {
        Lang::Vi => s.replace('.', ","),
        Lang::En => s,
    }
}

pub fn bytes(n: u64, lang: Lang) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if n < 1024 {
        return format!("{n} B");
    }
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    // Avoid "100.0 MB" when rounding crosses 100.
    if unit >= 2 && (value * 10.0).round() < 1000.0 {
        format!("{} {}", one_decimal(value, lang), UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

pub fn rate(n: u64, lang: Lang) -> String {
    format!("{}/s", bytes(n, lang))
}

pub fn percent(v: f32, lang: Lang) -> String {
    if !v.is_finite() || v < 0.05 {
        return "0%".to_string();
    }
    let v = f64::from(v);
    // Avoid "10.0%" when rounding crosses 10.
    if (v * 10.0).round() < 100.0 {
        format!("{}%", one_decimal(v, lang))
    } else {
        format!("{v:.0}%")
    }
}

pub fn count(n: u64, lang: Lang) -> String {
    let digits = n.to_string();
    let sep = match lang {
        Lang::Vi => ".",
        Lang::En => ",",
    };
    let mut groups: Vec<&str> = Vec::with_capacity(digits.len() / 3 + 1);
    let mut end = digits.len();
    while end > 3 {
        let start = end - 3;
        groups.push(&digits[start..end]);
        end = start;
    }
    groups.push(&digits[..end]);
    groups.reverse();
    groups.join(sep)
}

pub fn uptime(secs: u64, lang: Lang) -> String {
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let hours = rem / 3_600;
    let mins = (rem % 3_600) / 60;
    let s = rem % 60;
    if days == 0 {
        return format!("{hours:02}:{mins:02}:{s:02}");
    }
    let label = match lang {
        Lang::Vi => "ngày",
        Lang::En if days == 1 => "day",
        Lang::En => "days",
    };
    format!("{days} {label} {hours:02}:{mins:02}:{s:02}")
}

/// Processor time in 100 ns: tenths of a second as long as it is less than a minute.
pub fn spent(time: u64, lang: Lang) -> String {
    let tenths = time / 1_000_000;
    if tenths >= 600 {
        return uptime(tenths / 10, lang);
    }
    match lang {
        Lang::Vi => format!("{},{} giây", tenths / 10, tenths % 10),
        Lang::En => format!("{}.{} s", tenths / 10, tenths % 10),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn time_that_was_spent() {
        assert_eq!((super::spent(8_900_000, super::Lang::Vi), super::spent(599_000_000, super::Lang::En)), ("0,8 giây".into(), "59.9 s".into()));
        assert_eq!(super::spent(600_000_000, super::Lang::Vi), "00:01:00");
    }

    use super::*;

    #[test]
    fn folds_vietnamese_and_western_text() {
        assert_eq!(fold("Trình Duyệt Đen"), "trinh duyet den");
        assert_eq!(fold("Tri\u{0300}nh Duye\u{0302}\u{0323}t \u{0110}en"), "trinh duyet den");
        assert_eq!(fold("àáảãạăằắẳẵặâầấẩẫậ"), "aaaaaaaaaaaaaaaaa");
        assert_eq!(fold("ÀÁẢÃẠĂẰẮẲẴẶÂẦẤẨẪẬ"), "aaaaaaaaaaaaaaaaa");
        assert_eq!(fold("èéẻẽẹêềếểễệÈÉẺẼẸÊỀẾỂỄỆ"), "eeeeeeeeeeeeeeeeeeeeee");
        assert_eq!(fold("ìíỉĩịÌÍỈĨỊ"), "iiiiiiiiii");
        assert_eq!(fold("òóỏõọôồốổỗộơờớởỡợ"), "ooooooooooooooooo");
        assert_eq!(fold("ÒÓỎÕỌÔỒỐỔỖỘƠỜỚỞỠỢ"), "ooooooooooooooooo");
        assert_eq!(fold("ùúủũụưừứửữựÙÚỦŨỤƯỪỨỬỮỰ"), "uuuuuuuuuuuuuuuuuuuuuu");
        assert_eq!(fold("ỳýỷỹỵỲÝỶỸỴđĐ"), "yyyyyyyyyydd");
        assert_eq!(fold("Café naïve über Ångström Łódź Niño"), "cafe naive uber angstrom lodz nino");
    }

    #[test]
    fn matches_queries() {
        assert!(matches("", &[]));
        assert!(matches("   ", &["Trình Duyệt"]));
        assert!(matches("\u{0301}", &["abc"]));
        assert!(matches("trinh den", &["Trình Duyệt Đen", "browser.exe"]));
        assert!(matches("duyet browser", &["Trình Duyệt", "browser.exe"]));
        assert!(!matches("trinh firefox", &["Trình Duyệt", "browser.exe"]));
        assert!(!matches("abc", &[]));
    }

    #[test]
    fn formats_bytes_and_rate() {
        assert_eq!(Lang::default(), Lang::Vi);
        assert_eq!(bytes(0, Lang::Vi), "0 B");
        assert_eq!(bytes(1023, Lang::En), "1023 B");
        assert_eq!(bytes(1024, Lang::Vi), "1 KB");
        assert_eq!(bytes(512 * 1024, Lang::En), "512 KB");
        assert_eq!(bytes(1024 * 1024, Lang::Vi), "1,0 MB");
        assert_eq!(bytes(1536 * 1024, Lang::Vi), "1,5 MB");
        assert_eq!(bytes(1536 * 1024, Lang::En), "1.5 MB");
        assert_eq!(bytes(100 * 1024 * 1024 - 1, Lang::En), "100 MB");
        assert_eq!(bytes(100 * 1024 * 1024, Lang::Vi), "100 MB");
        assert_eq!(bytes(2 * 1024_u64.pow(3), Lang::Vi), "2,0 GB");
        assert_eq!(bytes(3 * 1024_u64.pow(4), Lang::En), "3.0 TB");
        assert_eq!(rate(1536 * 1024, Lang::Vi), "1,5 MB/s");
        assert_eq!(rate(1536 * 1024, Lang::En), "1.5 MB/s");
    }

    #[test]
    fn formats_percent() {
        assert_eq!(percent(0.0, Lang::Vi), "0%");
        assert_eq!(percent(0.049, Lang::En), "0%");
        assert_eq!(percent(-2.0, Lang::Vi), "0%");
        assert_eq!(percent(f32::NAN, Lang::Vi), "0%");
        assert_eq!(percent(0.4, Lang::Vi), "0,4%");
        assert_eq!(percent(0.4, Lang::En), "0.4%");
        assert_eq!(percent(9.94, Lang::Vi), "9,9%");
        assert_eq!(percent(9.96, Lang::En), "10%");
        assert_eq!(percent(37.0, Lang::Vi), "37%");
        assert_eq!(percent(100.0, Lang::En), "100%");
    }

    #[test]
    fn formats_count_and_uptime() {
        assert_eq!(count(0, Lang::Vi), "0");
        assert_eq!(count(999, Lang::En), "999");
        assert_eq!(count(12_345, Lang::Vi), "12.345");
        assert_eq!(count(12_345, Lang::En), "12,345");
        assert_eq!(count(1_000_000, Lang::Vi), "1.000.000");
        assert_eq!(count(1_000_000, Lang::En), "1,000,000");

        let hms = 4 * 3_600 + 5 * 60 + 6;
        assert_eq!(uptime(0, Lang::Vi), "00:00:00");
        assert_eq!(uptime(hms, Lang::En), "04:05:06");
        assert_eq!(uptime(86_400 + hms, Lang::En), "1 day 04:05:06");
        assert_eq!(uptime(86_400 + hms, Lang::Vi), "1 ngày 04:05:06");
        assert_eq!(uptime(3 * 86_400 + hms, Lang::En), "3 days 04:05:06");
        assert_eq!(uptime(3 * 86_400 + hms, Lang::Vi), "3 ngày 04:05:06");
    }
}
