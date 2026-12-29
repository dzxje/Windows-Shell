//! What programs have used since the window was opened. Windows keeps a longer history of its own, but shows it to nobody else.
use crate::model::{Id, Proc};
use crate::text::fold;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Used {
    pub title: String,
    pub path: String,
    /// Processor time in 100 ns.
    pub time: u64,
    /// Read and written.
    pub io: u64,
    /// The most memory all its processes had at once.
    pub memory: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Past {
    seen: HashMap<Id, (u64, u64)>,
    apps: HashMap<String, Used>,
    /// The youngest process of the first look: one that started later counts from its start.
    since: Option<u64>,
}

impl Past {
    /// Works with any time between two looks, because the numbers are those since a process started. Only what a process did
    /// between the last look and its end is lost.
    pub fn take(&mut self, procs: &[Proc]) {
        if procs.is_empty() {
            return;
        }
        let since = *self.since.get_or_insert_with(|| procs.iter().map(|p| p.id.start).max().unwrap_or(0));
        let mut memory: HashMap<String, u64> = HashMap::new();
        let mut seen = HashMap::with_capacity(procs.len());
        for p in procs {
            let (time, io) = match self.seen.get(&p.id) {
                Some(&(t, i)) => (p.time.saturating_sub(t), p.io.saturating_sub(i)),
                None if p.id.start > since => (p.time, p.io),
                None => (0, 0),
            };
            seen.insert(p.id, (p.time, p.io));
            let key = fold(if p.path.is_empty() { &p.name } else { &p.path });
            *memory.entry(key.clone()).or_default() += p.memory;
            let a = self.apps.entry(key).or_insert_with(|| Used { title: p.title.clone(), path: p.path.clone(), ..Used::default() });
            a.time += time;
            a.io += io;
        }
        for (key, now) in memory {
            if let Some(a) = self.apps.get_mut(&key) {
                a.memory = a.memory.max(now);
            }
        }
        self.seen = seen;
    }
    /// Every program with its key. Those that ended are still there.
    pub fn apps(&self) -> impl Iterator<Item = (&String, &Used)> {
        self.apps.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(pid: u32, start: u64, path: &str, time: u64, memory: u64) -> Proc {
        Proc { id: Id { pid, start }, path: path.into(), title: path.into(), time, io: time * 2, memory, ..Proc::default() }
    }

    #[test]
    fn counts_from_the_first_look_and_keeps_what_ended() {
        let mut p = Past::default();
        p.take(&[]);
        p.take(&[at(1, 10, "a", 500, 5), at(2, 20, "A", 100, 5)]);
        let of = |p: &Past, k: &str| p.apps().find(|(key, _)| *key == k).map(|(_, u)| (u.time, u.io, u.memory)).unwrap();
        assert_eq!(of(&p, "a"), (0, 0, 10), "what was before does not count");
        p.take(&[at(1, 10, "a", 530, 1), at(3, 30, "b", 7, 4)]);
        assert_eq!((of(&p, "a"), of(&p, "b")), ((30, 60, 10), (7, 14, 4)), "one that started since counts whole");
        // The number was used again.
        p.take(&[at(3, 40, "b", 2, 4)]);
        assert_eq!((of(&p, "a"), of(&p, "b")), ((30, 60, 10), (9, 18, 4)));
    }
}
