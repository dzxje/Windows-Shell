//! What the counters of Windows say about graphics cards. They name everything in the name of an instance, such as
//! `pid_1234_luid_0x00000000_0x0000C1D8_phys_0_eng_3_engtype_VideoDecode`.
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Engine<'a> {
    pub pid: u32,
    pub luid: u64,
    pub phys: u32,
    pub number: u32,
    pub kind: &'a str,
}

fn number(s: &str) -> Option<u64> {
    s.strip_prefix("0x").map_or_else(|| s.parse().ok(), |h| u64::from_str_radix(h, 16).ok())
}

/// The part between a word and the next underscore.
fn after<'a>(name: &'a str, word: &str) -> Option<&'a str> {
    let at = name.find(word)? + word.len();
    name[at..].split('_').next()
}

/// The card in the name of an instance.
pub fn luid(name: &str) -> Option<u64> {
    let at = name.find("luid_")? + 5;
    let mut parts = name[at..].split('_');
    let (high, low) = (number(parts.next()?)?, number(parts.next()?)?);
    Some(high << 32 | low)
}

pub fn pid(name: &str) -> Option<u32> {
    after(name, "pid_")?.parse().ok()
}

pub fn engine(name: &str) -> Option<Engine<'_>> {
    let kind = name.find("engtype_").map_or("", |at| name[at + 8..].split('#').next().unwrap_or(""));
    Some(Engine { pid: pid(name)?, luid: luid(name)?, phys: after(name, "phys_")?.parse().ok()?, number: after(name, "_eng_")?.parse().ok()?, kind })
}

/// How busy the cards and the processes are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Busy {
    /// Every process by its busiest engine. A sum would count a film twice that is decoded and shown.
    pub procs: HashMap<u32, f32>,
    /// Every card by its engines: what they do, and the busiest that does it, the busiest first.
    pub cards: HashMap<u64, Vec<(String, f32)>>,
}

pub fn busy<'a>(all: impl Iterator<Item = (Engine<'a>, f64)>) -> Busy {
    let mut out = Busy::default();
    let mut engines: HashMap<(u64, u32, u32), (&str, f64)> = HashMap::new();
    for (e, v) in all {
        let v = if v.is_finite() { v.max(0.0) } else { 0.0 };
        engines.entry((e.luid, e.phys, e.number)).or_insert((e.kind, 0.0)).1 += v;
        if v > 0.0 {
            let p = out.procs.entry(e.pid).or_default();
            *p = p.max(v.min(100.0) as f32);
        }
    }
    for ((luid, ..), (kind, v)) in engines {
        let kinds = out.cards.entry(luid).or_default();
        let v = v.min(100.0) as f32;
        match kinds.iter_mut().find(|(k, _)| k == kind) {
            Some((_, old)) => *old = old.max(v),
            None => kinds.push((kind.to_string(), v)),
        }
    }
    for kinds in out.cards.values_mut() {
        kinds.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: &str = "pid_1234_luid_0x00000001_0x0000C1D8_phys_0_eng_3_engtype_VideoDecode";

    #[test]
    fn names_are_taken_apart() {
        assert_eq!(engine(NAME), Some(Engine { pid: 1234, luid: 0x1_0000_c1d8, phys: 0, number: 3, kind: "VideoDecode" }));
        assert_eq!(engine("pid_7_luid_0x0_0x1_phys_0_eng_12_engtype_Compute 1#2").unwrap().kind, "Compute 1");
        assert_eq!(engine("pid_7_luid_0x0_0x1_phys_0_eng_12").unwrap().kind, "");
        assert_eq!((luid("luid_0x00000000_0x0000C1D8_phys_0"), pid("luid_0x0_0x1")), (Some(0xc1d8), None));
        for wrong in ["", "_Total", "pid_x_luid_0x0_0x1_phys_0_eng_1", "pid_1_luid_0x0"] {
            assert_eq!(engine(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_busiest_engine_counts() {
        let e = |pid, number, kind| Engine { pid, luid: 9, phys: 0, number, kind };
        let b = busy([(e(1, 0, "3D"), 30.0), (e(2, 0, "3D"), 25.0), (e(1, 1, "Copy"), 40.0), (e(3, 1, "Copy"), f64::NAN), (e(4, 2, "3D"), 180.0)].into_iter());
        assert_eq!((b.procs[&1], b.procs[&2], b.procs.get(&3), b.procs[&4]), (40.0, 25.0, None, 100.0));
        assert_eq!(b.cards[&9], [("3D".to_string(), 100.0), ("Copy".to_string(), 40.0)], "two engines of a kind are not added up");
    }
}
