//! Graphics cards, from the performance counters of Windows and from DXGI. Opened only when a page shows them.
use std::collections::{HashMap, HashSet};
use tasks_core::gpu;
use tasks_core::model::Gpu;
use windows::core::*;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Performance::*;

/// `PDH_FMT_NOCAP100` of pdh.h.
const NOCAP100: u32 = 0x8000;

struct Card {
    name: String,
    dedicated: u64,
    shared: u64,
}

struct Query {
    query: PDH_HQUERY,
    busy: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
    dedicated: PDH_HCOUNTER,
    shared: PDH_HCOUNTER,
}

impl Drop for Query {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

impl Query {
    fn open() -> Option<Query> {
        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(None, 0, &mut query) != ERROR_SUCCESS.0 {
                return None;
            }
            // Closes the query on every way out.
            let mut q = Query { query, busy: Default::default(), memory: Default::default(), dedicated: Default::default(), shared: Default::default() };
            let add = |path: PCWSTR, c: &mut PDH_HCOUNTER| PdhAddEnglishCounterW(query, path, 0, c) == ERROR_SUCCESS.0;
            if !add(w!(r"\GPU Engine(*)\Utilization Percentage"), &mut q.busy) {
                return None;
            }
            // Without these there are still the engines.
            add(w!(r"\GPU Process Memory(*)\Dedicated Usage"), &mut q.memory);
            add(w!(r"\GPU Adapter Memory(*)\Dedicated Usage"), &mut q.dedicated);
            add(w!(r"\GPU Adapter Memory(*)\Shared Usage"), &mut q.shared);
            Some(q)
        }
    }
}

/// What was read of the processes: how busy, and memory.
pub type Procs = HashMap<u32, (f32, u64)>;

#[derive(Default)]
pub struct Sampler {
    query: Option<Query>,
    /// It was tried and there are no such counters.
    none: bool,
    cards: HashMap<u64, Card>,
    /// Cards the counters name and DXGI does not, so that it is not asked every second.
    strange: HashSet<u64>,
    buf: Vec<u64>,
}

impl Sampler {
    /// The first call only starts the counting, and everything is 0.
    pub fn sample(&mut self) -> (Vec<Gpu>, Procs) {
        if self.query.is_none() && !self.none {
            self.query = Query::open();
            self.none = self.query.is_none();
        }
        let Some(q) = &self.query else { return Default::default() };
        if unsafe { PdhCollectQueryData(q.query) } != ERROR_SUCCESS.0 {
            return Default::default();
        }
        let buf = &mut self.buf;
        let mut engines: Vec<(String, f64)> = vec![];
        each(q.busy, buf, |name, v| engines.push((name, v)));
        let busy = gpu::busy(engines.iter().filter_map(|(n, v)| Some((gpu::engine(n)?, *v))));
        let mut procs: Procs = busy.procs.iter().map(|(&pid, &v)| (pid, (v, 0))).collect();
        each(q.memory, buf, |name, v| {
            if let Some(pid) = gpu::pid(&name).filter(|_| v > 0.0) {
                procs.entry(pid).or_default().1 += v as u64;
            }
        });
        let mut memory: HashMap<u64, (u64, u64)> = HashMap::new();
        each(q.dedicated, buf, |name, v| memory.entry(gpu::luid(&name).unwrap_or(0)).or_default().0 += v.max(0.0) as u64);
        each(q.shared, buf, |name, v| memory.entry(gpu::luid(&name).unwrap_or(0)).or_default().1 += v.max(0.0) as u64);

        // DXGI is asked only when a card is new, because asking may wake one that sleeps.
        let known: HashSet<u64> = memory.keys().chain(busy.cards.keys()).copied().collect();
        if known.iter().any(|l| !self.cards.contains_key(l) && !self.strange.contains(l)) {
            self.cards = cards().unwrap_or_default();
            self.strange = known.iter().filter(|l| !self.cards.contains_key(l)).copied().collect();
        }
        let mut gpus: Vec<Gpu> = self
            .cards
            .iter()
            .filter(|(l, _)| known.contains(l))
            .map(|(&luid, c)| {
                let engines = busy.cards.get(&luid).cloned().unwrap_or_default();
                let used = memory.get(&luid).copied().unwrap_or_default();
                Gpu { luid, name: c.name.clone(), busy: engines.first().map_or(0.0, |e| e.1), engines, dedicated: (used.0, c.dedicated), shared: (used.1, c.shared) }
            })
            .collect();
        // The one with the most memory of its own first, and always in the same order.
        gpus.sort_by(|a, b| b.dedicated.1.cmp(&a.dedicated.1).then(a.luid.cmp(&b.luid)));
        (gpus, procs)
    }
    /// Lets go of the counters when no page needs them.
    pub fn rest(&mut self) {
        self.query = None;
        self.buf = Vec::new();
    }
}

/// Every instance of a counter with its value.
fn each(c: PDH_HCOUNTER, buf: &mut Vec<u64>, mut f: impl FnMut(String, f64)) {
    // Unlimited above 100, because several processes share an engine and rounding is ours.
    let format = PDH_FMT(PDH_FMT_DOUBLE.0 | NOCAP100);
    unsafe {
        for _ in 0..4 {
            let (mut bytes, mut n) = ((buf.len() * 8) as u32, 0u32);
            let items = (!buf.is_empty()).then_some(buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>());
            match PdhGetFormattedCounterArrayW(c, format, &mut bytes, &mut n, items) {
                PDH_MORE_DATA => buf.resize((bytes as usize).div_ceil(8) + 512, 0),
                0 if items.is_some() => {
                    for i in std::slice::from_raw_parts(buf.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(), n as usize) {
                        // A process that has just come has no value yet.
                        if i.FmtValue.CStatus <= PDH_CSTATUS_NEW_DATA {
                            f(i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue);
                        }
                    }
                    return;
                }
                _ => return,
            }
        }
    }
}

fn cards() -> Result<HashMap<u64, Card>> {
    let mut out = HashMap::new();
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        for i in 0.. {
            let Ok(a) = factory.EnumAdapters1(i) else { break };
            let d = a.GetDesc1()?;
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let end = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
            let luid = (d.AdapterLuid.HighPart as u32 as u64) << 32 | d.AdapterLuid.LowPart as u64;
            out.insert(luid, Card { name: String::from_utf16_lossy(&d.Description[..end]).trim().into(), dedicated: d.DedicatedVideoMemory as u64, shared: d.SharedSystemMemory as u64 });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_possible_or_there_are_none() {
        let mut s = Sampler::default();
        s.sample();
        std::thread::sleep(std::time::Duration::from_millis(300));
        // A computer without a card, such as one that only runs tests, has none.
        let (gpus, procs) = s.sample();
        for g in &gpus {
            assert!(!g.name.is_empty() && (0.0..=100.0).contains(&g.busy), "{g:?}");
        }
        assert!(procs.values().all(|p| (0.0..=100.0).contains(&p.0)));
        s.rest();
        assert_eq!(s.sample().0.len(), gpus.len(), "it can be opened again");
    }
}
