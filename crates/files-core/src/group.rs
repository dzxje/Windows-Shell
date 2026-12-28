//! Headings by age when a folder is sorted by time: today, yesterday, this week and so on. Weeks start on Monday.
use crate::{
    entry::Entry,
    sort::{Key, Order},
    text::{civil_from_days, Lang, DAY},
};
use std::ops::Range;

/// From the newest to the oldest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Span {
    Today,
    Yesterday,
    /// Earlier this week.
    Week,
    /// Earlier this month.
    Month,
    /// Earlier this year.
    Year,
    Older,
}

impl Span {
    /// Both times are local seconds. A time in the future counts as today.
    pub fn of(modified: i64, now: i64) -> Span {
        let (day, today) = (modified.div_euclid(DAY), now.div_euclid(DAY));
        if day >= today {
            return Span::Today;
        }
        if day == today - 1 {
            return Span::Yesterday;
        }
        // 1970-01-01 was a Thursday, three days after a Monday.
        if day >= today - (today + 3).rem_euclid(7) {
            return Span::Week;
        }
        let ((y, m, _), (now_y, now_m, _)) = (civil_from_days(day), civil_from_days(today));
        match () {
            _ if y == now_y && m == now_m => Span::Month,
            _ if y == now_y => Span::Year,
            _ => Span::Older,
        }
    }
    pub fn label(self, lang: Lang) -> &'static str {
        let (vi, en) = match self {
            Span::Today => ("Hôm nay", "Today"),
            Span::Yesterday => ("Hôm qua", "Yesterday"),
            Span::Week => ("Trong tuần này", "Earlier this week"),
            Span::Month => ("Trong tháng này", "Earlier this month"),
            Span::Year => ("Trong năm nay", "Earlier this year"),
            Span::Older => ("Cũ hơn", "Older"),
        };
        match lang {
            Lang::Vi => vi,
            Lang::En => en,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub span: Span,
    /// Whether these are the folders that sit above the files. Always false when folders are not kept first.
    pub folders: bool,
    /// Positions in the sorted rows.
    pub rows: Range<usize>,
}

/// Cuts sorted rows into runs of the same age. Empty unless the order is by time. With folders first, folders and files are cut apart,
/// so a heading can come once for each. `local` turns an entry's UTC time into local seconds; `now` is already local.
pub fn groups(entries: &[Entry], rows: &[usize], order: Order, now: i64, local: impl Fn(i64) -> i64) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    if order.key != Key::Modified {
        return out;
    }
    for (at, &i) in rows.iter().enumerate() {
        let Some(e) = entries.get(i) else { continue };
        let (span, folders) = (Span::of(local(e.modified), now), order.folders_first && e.is_dir());
        match out.last_mut() {
            Some(g) if g.span == span && g.folders == folders => g.rows.end = at + 1,
            _ => out.push(Group { span, folders, rows: at..at + 1 }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{entry::Flags, sort::sort, text::days_from_civil};

    fn at(y: i64, m: u32, d: u32, h: i64) -> i64 {
        days_from_civil(y, m, d) * DAY + h * 3600
    }

    #[test]
    fn ages_from_a_thursday() {
        let now = at(2026, 12, 24, 10);
        let of = |y, m, d| Span::of(at(y, m, d, 12), now);
        assert_eq!(of(2026, 12, 24), Span::Today);
        assert_eq!(of(2026, 12, 23), Span::Yesterday);
        assert_eq!(of(2026, 12, 21), Span::Week);
        assert_eq!(of(2026, 12, 20), Span::Month);
        assert_eq!(of(2026, 12, 1), Span::Month);
        assert_eq!(of(2026, 11, 30), Span::Year);
        assert_eq!(of(2026, 1, 1), Span::Year);
        assert_eq!(of(2025, 12, 31), Span::Older);
    }
    #[test]
    fn the_week_and_yesterday_reach_across_months_and_years() {
        // Monday: Sunday is yesterday, Saturday is already last week.
        assert_eq!(Span::of(at(2026, 12, 27, 1), at(2026, 12, 28, 9)), Span::Yesterday);
        assert_eq!(Span::of(at(2026, 12, 26, 1), at(2026, 12, 28, 9)), Span::Month);
        // Friday 2 January 2026: Monday was in 2025.
        assert_eq!(Span::of(at(2025, 12, 29, 0), at(2026, 1, 2, 9)), Span::Week);
        assert_eq!(Span::of(at(2025, 12, 28, 0), at(2026, 1, 2, 9)), Span::Older);
        assert_eq!(Span::of(at(2025, 12, 31, 23), at(2026, 1, 1, 0)), Span::Yesterday);
    }
    #[test]
    fn the_future_is_today_and_extremes_do_not_panic() {
        assert_eq!(Span::of(at(2030, 1, 1, 0), at(2026, 1, 1, 0)), Span::Today);
        assert_eq!(Span::of(i64::MAX, 0), Span::Today);
        assert_eq!(Span::of(i64::MIN, 0), Span::Older);
    }
    #[test]
    fn rows_are_cut_by_age_and_folders_apart() {
        let now = at(2026, 12, 24, 10);
        let e: Vec<Entry> = [("old", false, at(2020, 1, 1, 0)), ("new", false, now), ("dir", true, now), ("new2", false, now - 60)]
            .into_iter()
            .map(|(name, dir, modified)| Entry { name: name.into(), flags: Flags { dir, ..Flags::default() }, size: 0, modified, created: 0 })
            .collect();
        let order = Order { key: Key::Modified, down: true, folders_first: true };
        let rows = sort(&e, order);
        let got = groups(&e, &rows, order, now, |t| t);
        let want = [(Span::Today, true, 0..1), (Span::Today, false, 1..3), (Span::Older, false, 3..4)];
        assert_eq!(got, want.map(|(span, folders, rows)| Group { span, folders, rows }));
        assert!(groups(&e, &rows, Order::default(), now, |t| t).is_empty());
        assert!(groups(&[], &[], order, now, |t| t).is_empty());
    }
    #[test]
    fn local_time_decides_the_day() {
        let e = [Entry { name: "a".into(), flags: Flags::default(), size: 0, modified: at(2026, 12, 23, 20), created: 0 }];
        let order = Order { key: Key::Modified, down: true, folders_first: true };
        let got = groups(&e, &[0], order, at(2026, 12, 24, 10), |t| t + 7 * 3600);
        assert_eq!(got[0].span, Span::Today);
    }
}
