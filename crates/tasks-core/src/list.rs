//! Grouping, filtering, sorting, and parent-child tree traversal for processes.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::model::{Id, Kind, Proc};
use crate::text::{fold, matches};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    Name,
    #[default]
    Cpu,
    Memory,
    Disk,
    Gpu,
}

#[derive(Clone, Debug, Default)]
pub struct View {
    pub sort: Sort,
    pub ascending: bool,
    pub query: String,
    pub open: HashSet<String>,
    pub flat: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Role {
    Section(Kind),
    Group { key: String, open: bool },
    Process,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub role: Role,
    pub depth: u8,
    pub title: String,
    pub path: String,
    pub ids: Vec<Id>,
    pub cpu: f32,
    pub memory: u64,
    pub disk: u64,
    pub gpu: f32,
    pub critical: bool,
    pub efficient: bool,
}

struct SortKey<'a> {
    folded_title: &'a str,
    cpu: f32,
    memory: u64,
    disk: u64,
    gpu: f32,
    id: Id,
}

struct GroupEntry<'a> {
    key: String,
    members: Vec<&'a Proc>,
    kind: Kind,
    title: String,
    folded_title: String,
    path: String,
    cpu: f32,
    memory: u64,
    disk: u64,
    gpu: f32,
    critical: bool,
    efficient: bool,
    min_id: Id,
}

fn cmp_key(a: &SortKey<'_>, b: &SortKey<'_>, sort: Sort, ascending: bool) -> Ordering {
    let primary = match sort {
        Sort::Name => a.folded_title.cmp(b.folded_title),
        Sort::Cpu => b.cpu.total_cmp(&a.cpu),
        Sort::Memory => b.memory.cmp(&a.memory),
        Sort::Disk => b.disk.cmp(&a.disk),
        Sort::Gpu => b.gpu.total_cmp(&a.gpu),
    };
    let primary = if ascending { primary.reverse() } else { primary };
    // Ties keep a fixed direction so rows never jump between equal readings.
    primary.then_with(|| a.folded_title.cmp(b.folded_title)).then_with(|| a.id.cmp(&b.id))
}

fn group_key(p: &Proc) -> String {
    if p.path.is_empty() {
        fold(&p.name)
    } else {
        fold(&p.path)
    }
}

fn process_row(p: &Proc, depth: u8) -> Row {
    let (title, path) = (p.title.clone(), p.path.clone());
    Row { role: Role::Process, depth, title, path, ids: vec![p.id], cpu: p.cpu, memory: p.memory, disk: p.disk, gpu: p.gpu, critical: p.critical, efficient: p.efficient }
}

fn section_row(kind: Kind, ids: Vec<Id>, cpu: f32, memory: u64, disk: u64, gpu: f32) -> Row {
    Row { role: Role::Section(kind), depth: 0, title: String::new(), path: String::new(), ids, cpu, memory, disk, gpu, critical: false, efficient: false }
}

fn group_row(g: GroupEntry<'_>, ids: Vec<Id>, open: bool) -> Row {
    let role = Role::Group { key: g.key, open };
    Row { role, depth: 0, title: g.title, path: g.path, ids, cpu: g.cpu, memory: g.memory, disk: g.disk, gpu: g.gpu, critical: g.critical, efficient: g.efficient }
}

fn sort_procs(procs: &mut [&Proc], sort: Sort, ascending: bool) {
    let mut keyed: Vec<_> = procs.iter().copied().map(|p| (p, fold(&p.title))).collect();
    keyed.sort_by(|(a, at), (b, bt)| {
        let ka = SortKey { folded_title: at, cpu: a.cpu, memory: a.memory, disk: a.disk, gpu: a.gpu, id: a.id };
        let kb = SortKey { folded_title: bt, cpu: b.cpu, memory: b.memory, disk: b.disk, gpu: b.gpu, id: b.id };
        cmp_key(&ka, &kb, sort, ascending)
    });
    for (slot, (p, _)) in procs.iter_mut().zip(keyed) {
        *slot = p;
    }
}

pub fn rows(procs: &[Proc], view: &View) -> Vec<Row> {
    let mut matching: Vec<&Proc> = procs.iter().filter(|p| matches(&view.query, &[&p.title, &p.name])).collect();
    if view.flat {
        sort_procs(&mut matching, view.sort, view.ascending);
        return matching.into_iter().map(|p| process_row(p, 0)).collect();
    }

    let has_query = fold(&view.query).split_whitespace().next().is_some();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<GroupEntry<'_>> = Vec::new();
    for p in matching {
        let key = group_key(p);
        if let Some(&idx) = by_key.get(&key) {
            let g = &mut groups[idx];
            g.members.push(p);
            g.kind = g.kind.min(p.kind);
            g.cpu += p.cpu;
            g.memory = g.memory.saturating_add(p.memory);
            g.disk = g.disk.saturating_add(p.disk);
            g.gpu = (g.gpu + p.gpu).min(100.0);
            g.critical |= p.critical;
            g.efficient &= p.efficient;
            g.min_id = g.min_id.min(p.id);
        } else {
            by_key.insert(key.clone(), groups.len());
            groups.push(GroupEntry {
                key,
                members: vec![p],
                kind: p.kind,
                title: p.title.clone(),
                folded_title: fold(&p.title),
                path: p.path.clone(),
                cpu: p.cpu,
                memory: p.memory,
                disk: p.disk,
                gpu: p.gpu,
                critical: p.critical,
                efficient: p.efficient,
                min_id: p.id,
            });
        }
    }

    let mut sections: [Vec<GroupEntry<'_>>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for g in groups {
        let slot = match g.kind {
            Kind::App => 0,
            Kind::Background => 1,
            Kind::Windows => 2,
        };
        sections[slot].push(g);
    }

    let mut out = Vec::new();
    for (kind, mut entries) in [Kind::App, Kind::Background, Kind::Windows].into_iter().zip(sections) {
        if entries.is_empty() {
            continue;
        }
        entries.sort_by(|a, b| {
            let ka = SortKey { folded_title: &a.folded_title, cpu: a.cpu, memory: a.memory, disk: a.disk, gpu: a.gpu, id: a.min_id };
            let kb = SortKey { folded_title: &b.folded_title, cpu: b.cpu, memory: b.memory, disk: b.disk, gpu: b.gpu, id: b.min_id };
            cmp_key(&ka, &kb, view.sort, view.ascending)
        });
        for entry in &mut entries {
            if entry.members.len() > 1 {
                sort_procs(&mut entry.members, view.sort, view.ascending);
            }
        }

        let mut section_ids = Vec::new();
        let mut section_cpu = 0.0_f32;
        let mut section_mem = 0_u64;
        let mut section_disk = 0_u64;
        let mut section_gpu = 0.0_f32;
        for entry in &entries {
            section_ids.extend(entry.members.iter().map(|p| p.id));
            section_cpu += entry.cpu;
            section_mem = section_mem.saturating_add(entry.memory);
            section_disk = section_disk.saturating_add(entry.disk);
            section_gpu = (section_gpu + entry.gpu).min(100.0);
        }
        out.push(section_row(kind, section_ids, section_cpu, section_mem, section_disk, section_gpu));

        for mut entry in entries {
            if entry.members.len() == 1 {
                out.push(process_row(entry.members[0], 0));
            } else {
                let open = has_query || view.open.contains(&entry.key);
                let members = std::mem::take(&mut entry.members);
                let ids: Vec<Id> = members.iter().map(|p| p.id).collect();
                out.push(group_row(entry, ids, open));
                if open {
                    for p in members {
                        out.push(process_row(p, 1));
                    }
                }
            }
        }
    }
    out
}

fn build_graph(procs: &[Proc]) -> (Vec<Option<usize>>, Vec<Vec<usize>>) {
    let mut by_pid: HashMap<u32, Vec<usize>> = HashMap::with_capacity(procs.len());
    for (i, p) in procs.iter().enumerate() {
        by_pid.entry(p.id.pid).or_default().push(i);
    }

    let mut parent_of = vec![None; procs.len()];
    let mut children = vec![Vec::new(); procs.len()];
    for (i, child) in procs.iter().enumerate() {
        let Some(cands) = by_pid.get(&child.parent) else { continue };
        // Windows reuses PIDs, so a parent must have started no later than the child.
        let parent = cands.iter().copied().filter(|&j| j != i && procs[j].id.start <= child.id.start).max_by_key(|&j| (procs[j].id.start, procs[j].id.pid, j));
        if let Some(p) = parent {
            parent_of[i] = Some(p);
            children[p].push(i);
        }
    }

    for list in &mut children {
        list.sort_by_key(|&i| (procs[i].id, i));
    }
    (parent_of, children)
}

pub fn tree(procs: &[Proc]) -> Vec<(usize, u8)> {
    let (parent_of, children) = build_graph(procs);
    let mut roots: Vec<usize> = parent_of.iter().enumerate().filter_map(|(i, p)| p.is_none().then_some(i)).collect();

    // Break any cycle at its smallest Id so every process appears exactly once.
    let mut state = vec![0_u8; procs.len()];
    let mut path: Vec<usize> = Vec::new();
    for start in 0..procs.len() {
        if state[start] != 0 {
            continue;
        }
        path.clear();
        let mut cur = Some(start);
        while let Some(u) = cur {
            if state[u] == 1 {
                if let Some(&root) = path.iter().position(|&x| x == u).and_then(|pos| path[pos..].iter().min_by_key(|&&x| (procs[x].id, x))) {
                    roots.push(root);
                }
                break;
            }
            if state[u] == 2 {
                break;
            }
            state[u] = 1;
            path.push(u);
            cur = parent_of[u];
        }
        for &u in &path {
            state[u] = 2;
        }
    }

    roots.sort_by_key(|&i| (procs[i].id, i));
    let mut visited = vec![false; procs.len()];
    let mut out = Vec::with_capacity(procs.len());
    let mut stack = Vec::new();
    for root in roots {
        if visited[root] {
            continue;
        }
        stack.push((root, 0_u8));
        while let Some((u, depth)) = stack.pop() {
            if visited[u] {
                continue;
            }
            visited[u] = true;
            out.push((u, depth));
            let next_depth = depth.saturating_add(1);
            for &child in children[u].iter().rev() {
                if !visited[child] {
                    stack.push((child, next_depth));
                }
            }
        }
    }
    out
}

pub fn below(procs: &[Proc], id: Id) -> Vec<Id> {
    let Some(start) = procs.iter().position(|p| p.id == id) else { return Vec::new() };
    let (_, children) = build_graph(procs);
    let mut visited = vec![false; procs.len()];
    let mut out = Vec::new();
    let mut stack = vec![(start, false)];
    visited[start] = true;
    while let Some((u, expanded)) = stack.pop() {
        if expanded {
            out.push(procs[u].id);
        } else {
            stack.push((u, true));
            for &child in children[u].iter().rev() {
                if !visited[child] {
                    visited[child] = true;
                    stack.push((child, false));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(pid: u32, start: u64) -> Id {
        Id { pid, start }
    }

    fn mk(pid: u32, start: u64, title: &str, kind: Kind) -> Proc {
        Proc { id: id(pid, start), title: title.into(), name: format!("{title}.exe"), kind, ..Proc::default() }
    }

    #[test]
    fn group_kinds_and_sections() {
        let mut app_main = mk(1, 10, "Browser", Kind::App);
        app_main.path = r"C:\Apps\Browser.exe".into();
        app_main.cpu = 1.5;
        app_main.memory = 200;
        app_main.disk = 10;
        app_main.efficient = true;

        let mut app_helper = mk(2, 11, "Browser Helper", Kind::Background);
        app_helper.path = r"c:\apps\browser.exe".into();
        app_helper.cpu = 2.5;
        app_helper.memory = 300;
        app_helper.disk = 20;
        app_helper.critical = true;
        app_helper.efficient = false;

        let mut bg_one = mk(3, 12, "Worker", Kind::Background);
        bg_one.name = "worker.exe".into();
        bg_one.efficient = true;

        let mut bg_two = mk(4, 13, "Worker", Kind::Windows);
        bg_two.name = "WORKER.EXE".into();
        bg_two.efficient = true;

        let win = mk(5, 14, "System", Kind::Windows);

        let procs = [app_main, app_helper, bg_one, bg_two, win];
        let out = rows(&procs, &View::default());

        assert_eq!(out.len(), 6);
        assert_eq!(out[0].role, Role::Section(Kind::App));
        assert_eq!(out[0].title, "");
        assert!((out[0].cpu - 4.0).abs() < 1e-5);
        assert_eq!(out[0].memory, 500);
        assert_eq!(out[0].disk, 30);
        assert_eq!(out[0].ids, [id(2, 11), id(1, 10)]);

        assert_eq!(out[1].role, Role::Group { key: r"c:\apps\browser.exe".into(), open: false });
        assert_eq!(out[1].depth, 0);
        assert_eq!(out[1].title, "Browser");
        assert!(out[1].critical);
        assert!(!out[1].efficient);

        assert_eq!(out[2].role, Role::Section(Kind::Background));
        assert_eq!(out[3].role, Role::Group { key: "worker.exe".into(), open: false });
        assert!(!out[3].critical);
        assert!(out[3].efficient);

        assert_eq!(out[4].role, Role::Section(Kind::Windows));
        assert_eq!(out[5].role, Role::Process);
        assert_eq!(out[5].ids, [id(5, 14)]);
    }

    #[test]
    fn open_closed_and_flat_modes() {
        let mut a = mk(1, 10, "App", Kind::App);
        a.path = r"C:\a.exe".into();
        a.cpu = 1.0;

        let mut b = mk(2, 11, "App", Kind::App);
        b.path = r"C:\a.exe".into();
        b.cpu = 5.0;

        let procs = [a, b];

        let closed = rows(&procs, &View::default());
        assert_eq!(closed.len(), 2);
        assert_eq!(closed[1].role, Role::Group { key: r"c:\a.exe".into(), open: false });

        let mut view = View::default();
        view.open.insert(r"c:\a.exe".into());
        let opened = rows(&procs, &view);
        assert_eq!(opened.len(), 4);
        assert_eq!(opened[1].role, Role::Group { key: r"c:\a.exe".into(), open: true });
        assert_eq!(opened[2].depth, 1);
        assert_eq!(opened[2].ids, [id(2, 11)]);
        assert_eq!(opened[3].depth, 1);
        assert_eq!(opened[3].ids, [id(1, 10)]);

        let flat_view = View { flat: true, ..View::default() };
        let flat = rows(&procs, &flat_view);
        assert_eq!(flat.len(), 2);
        assert_eq!(flat[0].role, Role::Process);
        assert_eq!(flat[0].depth, 0);
        assert_eq!(flat[0].ids, [id(2, 11)]);
        assert_eq!(flat[1].ids, [id(1, 10)]);
    }

    #[test]
    fn search_without_diacritics_opens_matching_group_members() {
        let mut p1 = mk(1, 10, "Trình Duyệt Đen", Kind::App);
        p1.path = r"C:\den.exe".into();
        p1.cpu = 1.0;

        let mut p2 = mk(2, 11, "Trình Duyệt Phụ", Kind::App);
        p2.path = r"C:\den.exe".into();
        p2.cpu = 3.0;

        let mut p3 = mk(3, 12, "Trình Duyệt Đen Phụ", Kind::App);
        p3.path = r"C:\den.exe".into();
        p3.cpu = 2.0;

        let procs = [p1, p2, p3];
        let view = View { query: "trinh den".into(), ..View::default() };
        let out = rows(&procs, &view);

        assert_eq!(out.len(), 4);
        assert_eq!(out[0].role, Role::Section(Kind::App));
        assert_eq!(out[0].ids, [id(3, 12), id(1, 10)]);
        assert_eq!(out[1].role, Role::Group { key: r"c:\den.exe".into(), open: true });
        assert!((out[1].cpu - 3.0).abs() < 1e-5);
        assert_eq!(out[2].ids, [id(3, 12)]);
        assert_eq!(out[3].ids, [id(1, 10)]);

        let single = rows(&procs, &View { query: "phu den".into(), ..View::default() });
        assert_eq!(single.len(), 2);
        assert_eq!(single[1].role, Role::Process);
        assert_eq!(single[1].ids, [id(3, 12)]);
    }

    #[test]
    fn stable_ties_and_sort_directions() {
        let mut p1 = mk(20, 10, "Đen", Kind::App);
        p1.cpu = 5.0;
        p1.memory = 100;
        p1.disk = 10;

        let mut p2 = mk(10, 10, "Den", Kind::App);
        p2.cpu = 5.0;
        p2.memory = 200;
        p2.disk = 20;

        let mut p3 = mk(30, 10, "An", Kind::App);
        p3.cpu = 5.0;
        p3.memory = 100;
        p3.disk = 10;

        let procs = [p1, p2, p3];
        let cpu_desc = rows(&procs, &View { flat: true, sort: Sort::Cpu, ascending: false, ..View::default() });
        assert_eq!(cpu_desc.iter().map(|r| r.ids[0]).collect::<Vec<_>>(), [id(30, 10), id(10, 10), id(20, 10)]);

        let name_asc = rows(&procs, &View { flat: true, sort: Sort::Name, ascending: false, ..View::default() });
        assert_eq!(name_asc.iter().map(|r| r.ids[0]).collect::<Vec<_>>(), [id(30, 10), id(10, 10), id(20, 10)]);

        let name_desc = rows(&procs, &View { flat: true, sort: Sort::Name, ascending: true, ..View::default() });
        assert_eq!(name_desc.iter().map(|r| r.ids[0]).collect::<Vec<_>>(), [id(10, 10), id(20, 10), id(30, 10)]);

        let mem_asc = rows(&procs, &View { flat: true, sort: Sort::Memory, ascending: true, ..View::default() });
        assert_eq!(mem_asc.iter().map(|r| r.ids[0]).collect::<Vec<_>>(), [id(30, 10), id(20, 10), id(10, 10)]);

        let disk_desc = rows(&procs, &View { flat: true, sort: Sort::Disk, ascending: false, ..View::default() });
        assert_eq!(disk_desc.iter().map(|r| r.ids[0]).collect::<Vec<_>>(), [id(10, 10), id(30, 10), id(20, 10)]);

        let mut nan_proc = mk(40, 10, "Nan", Kind::App);
        nan_proc.cpu = f32::NAN;
        let with_nan = rows(&[procs[0].clone(), nan_proc], &View { flat: true, sort: Sort::Cpu, ..View::default() });
        assert_eq!(with_nan.len(), 2);
    }

    #[test]
    fn tree_and_below_handle_reused_pid() {
        let mut old_child = mk(20, 100, "OldChild", Kind::Background);
        old_child.parent = 10;

        let mut reused = mk(10, 200, "Reused", Kind::Background);
        reused.parent = 0;

        let mut new_child = mk(30, 300, "NewChild", Kind::Background);
        new_child.parent = 10;

        let procs = [old_child, reused, new_child];
        assert_eq!(tree(&procs), [(1, 0), (2, 1), (0, 0)]);
        assert_eq!(below(&procs, id(10, 200)), [id(30, 300), id(10, 200)]);
        assert!(below(&procs, id(999, 1)).is_empty());
    }

    #[test]
    fn tree_and_below_handle_cycles() {
        let mut self_loop = mk(1, 10, "Idle", Kind::Windows);
        self_loop.parent = 1;

        let mut cyc_a = mk(10, 50, "A", Kind::Background);
        cyc_a.parent = 20;

        let mut cyc_b = mk(20, 50, "B", Kind::Background);
        cyc_b.parent = 10;

        let mut tail = mk(5, 60, "ChildOfA", Kind::Background);
        tail.parent = 10;

        let procs = [self_loop, cyc_b, tail, cyc_a];
        let walked = tree(&procs);
        assert_eq!(walked, [(0, 0), (3, 0), (2, 1), (1, 1)]);

        let mut seen: Vec<usize> = walked.iter().map(|&(i, _)| i).collect();
        seen.sort_unstable();
        assert_eq!(seen, [0, 1, 2, 3]);

        assert_eq!(below(&procs, id(10, 50)), [id(5, 60), id(20, 50), id(10, 50)]);
    }
}
