//! Sizes, counts and dates as a person reads them.

pub const DAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    Vi,
    En,
}

/// Days since 1970-01-01 of a date.
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - (month <= 2) as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// Year, month and day of a count of days since 1970-01-01.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (month <= 2) as i64, month, day)
}

/// A date and time on the user's own clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Civil {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

impl Civil {
    /// From local seconds since 1970.
    pub fn from_local(secs: i64) -> Civil {
        let (year, month, day) = civil_from_days(secs.div_euclid(DAY));
        let s = secs.rem_euclid(DAY) as u32;
        Civil { year, month, day, hour: s / 3600, minute: s / 60 % 60 }
    }
}

/// "Hôm nay 14:05", "Hôm qua 14:05", "30/12 22:10" earlier or later this year, and "30/12/2025" for other years.
pub fn date(when: Civil, now: Civil, lang: Lang) -> String {
    let days = |c: Civil| days_from_civil(c.year, c.month, c.day);
    let ago = days(now) - days(when);
    let clock = format!("{:02}:{:02}", when.hour, when.minute);
    match (ago, lang) {
        (0, Lang::Vi) => format!("Hôm nay {clock}"),
        (0, Lang::En) => format!("Today {clock}"),
        (1, Lang::Vi) => format!("Hôm qua {clock}"),
        (1, Lang::En) => format!("Yesterday {clock}"),
        _ if when.year == now.year => format!("{:02}/{:02} {clock}", when.day, when.month),
        _ => format!("{:02}/{:02}/{}", when.day, when.month, when.year),
    }
}

/// Bytes below 1 KB, then steps of 1024 as Explorer counts, with one decimal below 100. Cut off rather than rounded, so a file is never
/// shown as larger than it is. `decimal` is `,` or `.`.
pub fn size(bytes: u64, decimal: char) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    const UNITS: [&str; 6] = ["KB", "MB", "GB", "TB", "PB", "EB"];
    let step = ((bytes.ilog2() / 10) as usize).clamp(1, UNITS.len());
    let tenths = (bytes as u128 * 10) >> (10 * step);
    let (whole, part, unit) = (tenths / 10, tenths % 10, UNITS[step - 1]);
    if whole < 100 && part != 0 {
        format!("{whole}{decimal}{part} {unit}")
    } else {
        format!("{whole} {unit}")
    }
}

/// A number with its thousands apart. They are set apart by the mark that is not the decimal one.
pub fn thousands(n: u64, decimal: char) -> String {
    let mark = if decimal == ',' { '.' } else { ',' };
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() * 4 / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(mark);
        }
        out.push(c);
    }
    out
}

/// "1.234.567 byte", "1,234,567 bytes".
pub fn exact_bytes(n: u64, lang: Lang, decimal: char) -> String {
    let unit = if lang == Lang::En && n != 1 { "bytes" } else { "byte" };
    format!("{} {unit}", thousands(n, decimal))
}

/// "3 mục", "1 item".
pub fn count(n: usize, lang: Lang, decimal: char) -> String {
    let unit = match lang {
        Lang::Vi => "mục",
        Lang::En if n == 1 => "item",
        Lang::En => "items",
    };
    format!("{} {unit}", thousands(n as u64, decimal))
}

/// "Đã chọn 3 mục", "3 items selected".
pub fn selected(n: usize, lang: Lang, decimal: char) -> String {
    match lang {
        Lang::Vi => format!("Đã chọn {}", count(n, lang, decimal)),
        Lang::En => format!("{} selected", count(n, lang, decimal)),
    }
}

/// The free room on a drive: "Còn trống 12,3 GB / 100 GB".
pub fn free_space(free: u64, total: u64, lang: Lang, decimal: char) -> String {
    let (free, total) = (size(free, decimal), size(total, decimal));
    match lang {
        Lang::Vi => format!("Còn trống {free} / {total}"),
        Lang::En => format!("{free} free of {total}"),
    }
}

/// How many hundredths of the whole the part is, cut off and never above 100. Nothing of nothing is 0.
pub fn percent(part: u64, whole: u64) -> u8 {
    if whole == 0 {
        0
    } else {
        (part as u128 * 100 / whole as u128).min(100) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_dates_go_both_ways() {
        for z in -200_000..200_000 {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z);
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(Civil::from_local(-60), Civil { year: 1969, month: 12, day: 31, hour: 23, minute: 59 });
    }
    #[test]
    fn dates_read_by_how_long_ago() {
        let at = |y, m, d, h, min| Civil { year: y, month: m, day: d, hour: h, minute: min };
        let now = at(2026, 12, 31, 15, 0);
        assert_eq!(date(at(2026, 12, 31, 14, 5), now, Lang::Vi), "Hôm nay 14:05");
        assert_eq!(date(at(2026, 12, 30, 0, 0), now, Lang::En), "Yesterday 00:00");
        assert_eq!(date(at(2026, 3, 4, 22, 10), now, Lang::Vi), "04/03 22:10");
        assert_eq!(date(at(2025, 12, 30, 22, 10), now, Lang::Vi), "30/12/2025");
        assert_eq!(date(at(2025, 12, 31, 9, 0), at(2026, 1, 1, 0, 0), Lang::Vi), "Hôm qua 09:00");
        assert_eq!(date(at(2027, 1, 1, 9, 0), now, Lang::Vi), "01/01/2027");
    }
    #[test]
    fn sizes_step_by_1024_and_are_never_rounded_up() {
        assert_eq!(size(0, ','), "0 B");
        assert_eq!(size(1023, ','), "1023 B");
        assert_eq!(size(1024, ','), "1 KB");
        assert_eq!(size(2_516_582, ','), "2,3 MB");
        assert_eq!(size(2_516_583, ','), "2,4 MB");
        assert_eq!(size(1536, '.'), "1.5 KB");
        assert_eq!(size(1_048_575, ','), "1023 KB");
        assert_eq!(size(150 * 1024 * 1024 + 900_000, ','), "150 MB");
        assert_eq!(size(u64::MAX, ','), "15,9 EB");
    }
    #[test]
    fn numbers_counts_and_room() {
        assert_eq!(thousands(0, ','), "0");
        assert_eq!(thousands(1000, ','), "1.000");
        assert_eq!(thousands(u64::MAX, '.'), "18,446,744,073,709,551,615");
        assert_eq!(exact_bytes(1_234_567, Lang::Vi, ','), "1.234.567 byte");
        assert_eq!(exact_bytes(1, Lang::En, '.'), "1 byte");
        assert_eq!(exact_bytes(0, Lang::En, '.'), "0 bytes");
        assert_eq!(count(1, Lang::En, '.'), "1 item");
        assert_eq!(count(0, Lang::Vi, ','), "0 mục");
        assert_eq!(selected(2, Lang::En, '.'), "2 items selected");
        assert_eq!(free_space(1024, 2048, Lang::Vi, ','), "Còn trống 1 KB / 2 KB");
        assert_eq!((percent(0, 0), percent(1, 3), percent(u64::MAX, u64::MAX), percent(5, 1)), (0, 33, 100, 100));
    }
}
