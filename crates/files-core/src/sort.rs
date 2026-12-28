//! The order of a folder. Names compare the way people count: "ảnh 2" comes before "ảnh 10".
use crate::{entry::Entry, fold::fold, kind::Kind};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Key {
    #[default]
    Name,
    Modified,
    Kind,
    Size,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Order {
    pub key: Key,
    /// Largest, newest or last first. Entries equal by that key still run by name from the top.
    pub down: bool,
    /// Folders stay above files whichever way the order runs.
    pub folders_first: bool,
}

impl Default for Order {
    fn default() -> Self {
        Self { key: Key::Name, down: false, folders_first: true }
    }
}

/// Bytes that sort naturally when compared as they are. A run of digits is written as the digit `0`, the length of the number without
/// its leading zeros, and then the number, so it is never parsed and cannot overflow however long it is.
fn natural_key(name: &str) -> Vec<u8> {
    let folded = fold(name);
    let bytes = folded.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + 12);
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        let end = i + bytes[i..].iter().take_while(|b| b.is_ascii_digit()).count();
        while i < end && bytes[i] == b'0' {
            i += 1;
        }
        out.push(b'0');
        out.extend_from_slice(&u32::try_from(end - i).unwrap_or(u32::MAX).to_be_bytes());
        out.extend_from_slice(&bytes[i..end]);
        i = end;
    }
    out
}

/// Two names as `sort` would order them: naturally, ignoring case and accents, and by the exact text when that says they are equal.
pub fn compare_names(a: &str, b: &str) -> Ordering {
    natural_key(a).cmp(&natural_key(b)).then_with(|| a.cmp(b))
}

struct Row<'a> {
    file: bool,
    /// The kind, size or time that is compared before the name.
    number: i128,
    ext: String,
    key: Vec<u8>,
    name: &'a str,
}

/// The positions of the entries in the order they are shown.
pub fn sort(entries: &[Entry], order: Order) -> Vec<usize> {
    let rows: Vec<Row> = entries
        .iter()
        .map(|e| {
            let ext = if order.key == Key::Kind { e.ext() } else { String::new() };
            let number = match order.key {
                Key::Name => 0,
                Key::Modified => e.modified as i128,
                Key::Size => e.size as i128,
                Key::Kind => Kind::of(e) as i128,
            };
            Row { file: order.folders_first && !e.is_dir(), number, ext, key: natural_key(&e.name), name: &e.name }
        })
        .collect();
    let mut out: Vec<usize> = (0..entries.len()).collect();
    out.sort_unstable_by(|&i, &j| {
        let (a, b) = (&rows[i], &rows[j]);
        let by_name = || a.key.cmp(&b.key).then_with(|| a.name.cmp(b.name));
        let turn = |o: Ordering| if order.down { o.reverse() } else { o };
        a.file
            .cmp(&b.file)
            .then_with(|| match order.key {
                Key::Name => turn(by_name()),
                _ => turn(a.number.cmp(&b.number).then_with(|| a.ext.cmp(&b.ext))).then_with(by_name),
            })
            .then(i.cmp(&j))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::Flags;

    fn entry(name: &str, dir: bool, size: u64, modified: i64) -> Entry {
        Entry { name: name.into(), flags: Flags { dir, ..Flags::default() }, size, modified, created: 0 }
    }
    fn files(names: &[&str]) -> Vec<Entry> {
        names.iter().map(|n| entry(n, false, 0, 0)).collect()
    }
    fn names(entries: &[Entry], order: Order) -> Vec<&str> {
        sort(entries, order).into_iter().map(|i| entries[i].name.as_str()).collect()
    }
    fn by(key: Key, down: bool) -> Order {
        Order { key, down, folders_first: true }
    }

    #[test]
    fn numbers_in_names_count() {
        let e = files(&["ảnh 10.jpg", "Ảnh 2.jpg", "anh 1.jpg", "ảnh 02b.jpg", "ảnh.jpg"]);
        assert_eq!(names(&e, Order::default()), ["anh 1.jpg", "Ảnh 2.jpg", "ảnh 02b.jpg", "ảnh 10.jpg", "ảnh.jpg"]);
    }
    #[test]
    fn a_number_of_any_length_compares_without_overflow() {
        let (a, b) = (format!("x{}", "9".repeat(400)), format!("x1{}", "0".repeat(400)));
        assert_eq!(compare_names(&a, &b), Ordering::Less);
        assert_eq!(compare_names("18446744073709551616", "18446744073709551615"), Ordering::Greater);
        assert_eq!(compare_names("a000", "a0"), Ordering::Greater);
        assert_eq!(compare_names("a0", "a1"), Ordering::Less);
    }
    #[test]
    fn case_and_accent_twins_keep_one_order_whatever_the_input_order() {
        let a = files(&["a.txt", "A.txt", "á.txt", "a.txt"]);
        let b = files(&["á.txt", "a.txt", "a.txt", "A.txt"]);
        assert_eq!(names(&a, Order::default()), names(&b, Order::default()));
        assert_eq!(names(&a, Order::default()), ["A.txt", "a.txt", "a.txt", "á.txt"]);
        assert_eq!(sort(&files(&["x", "x"]), Order::default()), [0, 1]);
    }
    #[test]
    fn folders_stay_first_in_both_directions() {
        let e = vec![entry("b", false, 0, 0), entry("z", true, 0, 0), entry("a", false, 0, 0), entry("y", true, 0, 0)];
        assert_eq!(names(&e, by(Key::Name, false)), ["y", "z", "a", "b"]);
        assert_eq!(names(&e, by(Key::Name, true)), ["z", "y", "b", "a"]);
        assert_eq!(names(&e, Order { folders_first: false, ..Order::default() }), ["a", "b", "y", "z"]);
    }
    #[test]
    fn size_time_and_kind_fall_back_to_the_name() {
        let e = vec![entry("c.txt", false, 5, i64::MAX), entry("b.png", false, u64::MAX, i64::MIN), entry("a.txt", false, 5, 0), entry("d.jpg", false, 1, 0)];
        assert_eq!(names(&e, by(Key::Size, false)), ["d.jpg", "a.txt", "c.txt", "b.png"]);
        assert_eq!(names(&e, by(Key::Size, true)), ["b.png", "a.txt", "c.txt", "d.jpg"]);
        assert_eq!(names(&e, by(Key::Modified, true)), ["c.txt", "a.txt", "d.jpg", "b.png"]);
        assert_eq!(names(&e, by(Key::Kind, false)), ["d.jpg", "b.png", "a.txt", "c.txt"]);
    }
    #[test]
    fn nothing_one_thing_and_odd_names_are_fine() {
        assert!(sort(&[], Order::default()).is_empty());
        assert_eq!(sort(&files(&["a"]), Order::default()), [0]);
        let long = "é".repeat(10_000);
        let e = files(&["📁", "\u{301}", "", &long]);
        assert_eq!(names(&e, Order::default()), ["", "\u{301}", long.as_str(), "📁"]);
    }

    /// `cargo test -p files-core --release -- --ignored --nocapture`
    #[test]
    #[ignore = "a timing, only meaningful in release"]
    fn a_hundred_thousand_entries_sort_and_group_quickly() {
        let e: Vec<Entry> = (0..100_000u64)
            .map(|i| {
                let n = i.wrapping_mul(2_654_435_761) % 100_000;
                entry(&format!("Ảnh chụp màn hình {n} - bản {}.png", i % 7), i % 20 == 0, n * 31, 1_790_000_000 - (n as i64) * 400)
            })
            .collect();
        for key in [Key::Name, Key::Modified, Key::Kind, Key::Size] {
            let order = by(key, key == Key::Modified);
            let start = std::time::Instant::now();
            let rows = sort(&e, order);
            let sorted = start.elapsed();
            let groups = crate::group::groups(&e, &rows, order, 1_790_000_000, |t| t + 7 * 3600);
            let all = start.elapsed();
            println!("{key:?}: sort {sorted:?}, with {} groups {all:?}", groups.len());
            assert!(all.as_millis() < 200);
        }
    }
}
