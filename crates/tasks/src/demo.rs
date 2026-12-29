//! Deterministic sample state for screenshots and layout tests.
use crate::look::Look;
use crate::state::{self, Act, Ask, Item, Menu, Metric, Page, RowKey, RunBox, State, Todo, PAST};
use crate::views::table;
use tasks_core::list::Role;
use tasks_core::model::{Disk, Gpu, Id, Kind, Net, Priority, Proc, Reading, Run, Service, Session, Source, Startup, Verb};
use tasks_core::past::Past;
use tasks_core::text::Lang;

const MB: u64 = 1024 * 1024;
const GB: u64 = 1024 * MB;

fn t(lang: Lang, vi: &str, en: &str) -> String {
    match lang {
        Lang::Vi => vi,
        Lang::En => en,
    }
    .into()
}

#[allow(clippy::too_many_arguments)]
fn proc(pid: u32, parent: u32, name: &str, title: String, path: &str, kind: Kind, cpu: f32, memory_mb: u64, disk_kb: u64) -> Proc {
    Proc {
        id: Id { pid, start: 133_800_000_000_000_000 + u64::from(pid) },
        parent,
        name: name.into(),
        title,
        path: path.into(),
        kind,
        cpu,
        memory: memory_mb * MB,
        disk: disk_kb * 1024,
        critical: false,
        efficient: false,
        threads: 4 + pid % 23,
        session: if kind == Kind::Windows { 0 } else { 1 },
        ..Proc::default()
    }
}

fn reading_at(step: usize, lang: Lang, proc_count: u32) -> Reading {
    let x = step as f32 * 0.22;
    let cpu = (28.0 + 9.0 * x.sin() + 4.5 * (x * 2.3 + 0.7).sin() + 2.0 * (x * 4.1).cos()).clamp(4.0, 96.0);
    let cores = (0..8)
        .map(|c| {
            let phase = c as f32 * 0.85;
            (cpu + 14.0 * (x * 1.4 + phase).sin() + 7.0 * (x * 2.9 - phase * 0.6).cos()).clamp(2.0, 98.0)
        })
        .collect();
    let mem_gb = 9.4 + 0.55 * (x * 0.5).sin() + 0.25 * (x * 1.7 + 1.1).cos();
    let memory_used = (mem_gb * GB as f32) as u64;
    let memory_total = 16 * GB;
    let disk_active = (18.0 + 14.0 * (x * 1.1 + 0.4).sin() + 6.0 * (x * 3.1).cos()).clamp(1.0, 92.0);
    let read = ((2.4 + 2.2 * (x * 0.9 + 0.3).sin().abs() + 1.5 * (x * 2.7).cos().abs()) * MB as f32) as u64;
    let write = ((0.9 + 1.1 * (x * 1.3 + 1.2).sin().abs() + 0.6 * (x * 3.4).sin().abs()) * MB as f32) as u64;
    let down = ((380.0 + 720.0 * (x * 0.8).sin().abs() + 410.0 * (x * 2.1 + 0.5).cos().abs()) * 1024.0) as u64;
    let gpu = (24.0 + 13.0 * (x * 0.7 + 0.6).sin() + 7.0 * (x * 2.2).cos()).clamp(2.0, 95.0);
    let up = ((95.0 + 190.0 * (x * 1.1 + 0.9).sin().abs() + 85.0 * (x * 2.8).cos().abs()) * 1024.0) as u64;

    Reading {
        cpu,
        cores,
        cpu_name: t(lang, "Bộ xử lý mẫu 8 nhân", "Sample 8-Core Processor"),
        memory_used,
        memory_total,
        committed: (11.8 * GB as f32) as u64,
        commit_limit: 24 * GB,
        cached: (3.1 * GB as f32) as u64,
        processes: proc_count,
        threads: 412,
        handles: 18_640,
        uptime: 3 * 86_400 + 4 * 3_600 + 18 * 60 + step as u64,
        disks: vec![Disk { index: 0, read, write, active: disk_active }],
        nets: vec![Net { name: "Wi-Fi".into(), down, up }],
        gpus: vec![Gpu {
            luid: 1,
            name: t(lang, "Card đồ họa mẫu 8 GB", "Sample Graphics 8 GB"),
            busy: gpu,
            engines: vec![("3D".into(), gpu), ("VideoDecode".into(), 11.0), ("Copy".into(), 1.4)],
            dedicated: ((2.6 * GB as f32) as u64, 8 * GB),
            shared: (212 * MB, 8 * GB),
        }],
    }
}

pub fn state(dark: bool, lang: Lang, page: Page) -> State {
    let mut st = State { page, lang, look: Look::plain(dark), elevated: false, ..Default::default() };

    let cloud_title = t(lang, "Trình duyệt Mây", "Cloud Browser");
    let leaf_title = t(lang, "Ghi chú Lá", "Leaf Notes");
    let leaf_name = leaf_title.clone();

    let mut procs = vec![
        // App group 1: Cloud Browser (5 processes)
        proc(1001, 0, "cloud.exe", cloud_title.clone(), r"C:\Demo\cloud.exe", Kind::App, 4.2, 420, 320),
        proc(1002, 1001, "cloud.exe", cloud_title.clone(), r"C:\Demo\cloud.exe", Kind::App, 3.6, 510, 140),
        proc(1003, 1001, "cloud.exe", cloud_title.clone(), r"C:\Demo\cloud.exe", Kind::App, 1.8, 290, 60),
        proc(1004, 1001, "cloud.exe", cloud_title.clone(), r"C:\Demo\cloud.exe", Kind::App, 0.9, 185, 24),
        proc(1005, 1001, "cloud.exe", cloud_title, r"C:\Demo\cloud.exe", Kind::App, 0.4, 128, 12),
        // App group 2: Leaf Notes (3 processes)
        proc(1011, 0, "leaf.exe", leaf_title.clone(), r"C:\Demo\leaf.exe", Kind::App, 1.2, 240, 88),
        proc(1012, 1011, "leaf.exe", leaf_title.clone(), r"C:\Demo\leaf.exe", Kind::App, 0.5, 162, 30),
        proc(1013, 1011, "leaf.exe", leaf_title, r"C:\Demo\leaf.exe", Kind::App, 0.2, 96, 8),
        // Single-process apps (4 apps)
        proc(1021, 0, "quill.exe", t(lang, "Trình soạn Văn", "Quill Editor"), r"C:\Demo\quill.exe", Kind::App, 2.1, 310, 180),
        proc(1022, 0, "wave.exe", t(lang, "Nghe nhạc Sóng", "Wave Player"), r"C:\Demo\wave.exe", Kind::App, 0.8, 142, 64),
        proc(1023, 0, "glass.exe", t(lang, "Xem ảnh Kính", "Glass Viewer"), r"C:\Demo\glass.exe", Kind::App, 0.3, 118, 42),
        proc(1024, 0, "seed.exe", t(lang, "Bảng tính Hạt", "Seed Calc"), r"C:\Demo\seed.exe", Kind::App, 0.4, 134, 18),
        // Background processes (12)
        proc(2001, 0, "boxsync.exe", t(lang, "Đồng bộ Hộp", "Box Sync"), r"C:\Demo\boxsync.exe", Kind::Background, 0.7, 94, 210),
        proc(2002, 0, "indexer.exe", t(lang, "Lập chỉ mục", "Index Helper"), r"C:\Demo\indexer.exe", Kind::Background, 1.4, 112, 480),
        proc(2003, 0, "soundagent.exe", t(lang, "Dịch vụ Âm thanh", "Sound Agent"), r"C:\Demo\soundagent.exe", Kind::Background, 0.4, 48, 0),
        proc(2004, 0, "fileguard.exe", t(lang, "Bảo vệ Tệp", "File Guard"), r"C:\Demo\fileguard.exe", Kind::Background, 1.6, 176, 360),
        proc(2005, 0, "fontkeeper.exe", t(lang, "Quản lý Phông", "Font Keeper"), r"C:\Demo\fontkeeper.exe", Kind::Background, 0.1, 36, 0),
        proc(2006, 0, "alarm.exe", t(lang, "Báo thức Nhẹ", "Quiet Alarm"), r"C:\Demo\alarm.exe", Kind::Background, 0.0, 28, 0),
        proc(2007, 0, "batterywatch.exe", t(lang, "Theo dõi Pin", "Battery Watch"), r"C:\Demo\batterywatch.exe", Kind::Background, 0.1, 24, 0),
        proc(2008, 0, "pkgupd.exe", t(lang, "Cập nhật Gói", "Package Updater"), r"C:\Demo\pkgupd.exe", Kind::Background, 0.5, 68, 92),
        proc(2009, 0, "printhelp.exe", t(lang, "Trợ lý In", "Print Helper"), r"C:\Demo\printhelp.exe", Kind::Background, 0.0, 32, 0),
        proc(2010, 0, "clipstore.exe", t(lang, "Bộ nhớ tạm", "Clip Store"), r"C:\Demo\clipstore.exe", Kind::Background, 0.1, 44, 4),
        proc(2011, 0, "linkdaemon.exe", t(lang, "Quản lý Mạng", "Link Daemon"), r"C:\Demo\linkdaemon.exe", Kind::Background, 0.3, 52, 16),
        proc(2012, 0, "devbridge.exe", t(lang, "Cầu nối Thiết bị", "Device Bridge"), r"C:\Demo\devbridge.exe", Kind::Background, 0.2, 46, 10),
        // Windows processes (8)
        proc(3001, 3003, "servicehost.exe", t(lang, "Máy chủ dịch vụ", "Service host"), r"C:\Demo\servicehost.exe", Kind::Windows, 0.9, 124, 40),
        proc(3002, 3003, "compositor.exe", t(lang, "Trình ghép cửa sổ", "Window compositor"), r"C:\Demo\compositor.exe", Kind::Windows, 2.8, 214, 0),
        proc(3003, 0, "sysrunner.exe", t(lang, "Khởi chạy hệ thống", "System runner"), r"C:\Demo\sysrunner.exe", Kind::Windows, 0.3, 62, 14),
        proc(3004, 3003, "displaycore.exe", t(lang, "Nhân đồ họa", "Display core"), r"C:\Demo\displaycore.exe", Kind::Windows, 0.6, 88, 0),
        proc(3005, 3003, "sessionkeeper.exe", t(lang, "Quản lý phiên", "Session keeper"), r"C:\Demo\sessionkeeper.exe", Kind::Windows, 0.2, 42, 6),
        proc(3006, 3003, "memservice.exe", t(lang, "Dịch vụ bộ nhớ", "Memory service"), r"C:\Demo\memservice.exe", Kind::Windows, 0.5, 196, 22),
        proc(3007, 3003, "coreguard.exe", t(lang, "Bảo mật lõi", "Core guard"), r"C:\Demo\coreguard.exe", Kind::Windows, 0.4, 74, 18),
        proc(3008, 3003, "sysclock.exe", t(lang, "Thời gian hệ thống", "System clock"), r"C:\Demo\sysclock.exe", Kind::Windows, 0.0, 18, 0),
    ];

    if let Some(p) = procs.iter_mut().find(|p| p.id.pid == 1022) {
        p.efficient = true;
    }
    if let Some(p) = procs.iter_mut().find(|p| p.id.pid == 3003) {
        p.critical = true;
    }

    for (pid, gpu) in [(1001, 9.0), (1002, 14.2), (1022, 2.6), (3002, 18.4), (1023, 0.8)] {
        if let Some(p) = procs.iter_mut().find(|p| p.id.pid == pid) {
            p.gpu = gpu;
        }
    }
    for p in &mut procs {
        p.priority = match p.id.pid {
            2003 => Priority::High,
            3002 => Priority::Above,
            2002 | 1022 => Priority::Idle,
            2008 => Priority::Below,
            _ => Priority::Normal,
        };
        p.suspended = p.id.pid == 2006;
        p.hung = p.id.pid == 1024;
        if p.session == 1 {
            p.user = Some("An".into());
            p.command = Some(if p.parent == 0 { format!("\"{}\"", p.path) } else { format!("\"{}\" --type=helper --parent={} --quiet", p.path, p.parent) }.into());
        }
    }
    // Two looks, one before anything was done and one after.
    let mut past = Past::default();
    past.take(&procs);
    for p in &mut procs {
        p.time = (p.cpu * 4_600.0) as u64 * 10_000_000 / 10 + u64::from(p.id.pid % 7) * 10_000_000;
        p.io = p.disk * 900 + p.memory / 3;
    }
    past.take(&procs);
    st.past = past;
    st.sessions = vec![Session { id: 1, user: "An".into(), away: false, mine: true }, Session { id: 2, user: t(lang, "Bình", "Ben"), away: true, mine: false }];
    let mut guest = proc(4001, 0, "leaf.exe", leaf_name, r"C:\Demo\leaf.exe", Kind::Background, 0.0, 86, 0);
    guest.session = 2;
    procs.push(guest);
    let service = |name: &str, vi: &str, en: &str, pid: u32| Service {
        name: name.into(),
        title: t(lang, vi, en),
        state: if pid > 0 { Run::Running } else { Run::Stopped },
        pid,
        can_stop: pid > 0 && pid != 3003,
    };
    st.services = Some(vec![
        service("SoundAgent", "Dịch vụ Âm thanh", "Sound Agent", 2003),
        service("FileGuard", "Bảo vệ Tệp", "File Guard", 2004),
        service("FontKeeper", "Quản lý Phông", "Font Keeper", 2005),
        service("PkgUpdate", "Cập nhật Gói", "Package Updater", 0),
        service("PrintHelp", "Trợ lý In", "Print Helper", 2009),
        service("LinkDaemon", "Quản lý Mạng", "Link Daemon", 2011),
        service("DevBridge", "Cầu nối Thiết bị", "Device Bridge", 0),
        service("CoreGuard", "Bảo mật lõi", "Core Guard", 3007),
        service("SysClock", "Thời gian hệ thống", "System Clock", 3008),
        service("MemService", "Dịch vụ Bộ nhớ", "Memory Service", 3006),
        service("RemoteDesk", "Điều khiển từ xa", "Remote Desk", 0),
        service("BackupNight", "Sao lưu ban đêm", "Night Backup", 0),
        service("SysRunner", "Khởi chạy hệ thống", "System Runner", 3003),
    ]);
    let text = t(
        lang,
        "Giữ cho tiếng của mọi chương trình ra đúng loa. Khi dịch vụ này dừng, máy sẽ không có tiếng.",
        "Brings the sound of every program to the right speaker. Without it the computer is silent.",
    );
    st.about.insert("SoundAgent".into(), Some(text));

    let startup = vec![
        Startup {
            source: Source::UserRun,
            key: "CloudBrowser".into(),
            title: t(lang, "Trình duyệt Mây", "Cloud Browser"),
            publisher: t(lang, "Xưởng Mây", "Cloud Studio"),
            path: r"C:\Demo\cloud.exe".into(),
            enabled: true,
        },
        Startup {
            source: Source::UserRun,
            key: "LeafNotes".into(),
            title: t(lang, "Ghi chú Lá", "Leaf Notes"),
            publisher: t(lang, "Nhóm Lá", "Leaf Workshop"),
            path: r"C:\Demo\leaf.exe".into(),
            enabled: true,
        },
        Startup {
            source: Source::UserRun,
            key: "BoxSync".into(),
            title: t(lang, "Đồng bộ Hộp", "Box Sync"),
            publisher: t(lang, "Phòng Hộp", "Box Labs"),
            path: r"C:\Demo\boxsync.exe".into(),
            enabled: true,
        },
        Startup {
            source: Source::UserRun,
            key: "WavePlayer".into(),
            title: t(lang, "Nghe nhạc Sóng", "Wave Player"),
            publisher: t(lang, "Âm thanh Sóng", "Wave Audio"),
            path: r"C:\Demo\wave.exe".into(),
            enabled: false,
        },
        Startup { source: Source::UserFolder, key: "alarm.lnk".into(), title: t(lang, "Báo thức Nhẹ", "Quiet Alarm"), publisher: String::new(), path: r"C:\Demo\alarm.exe".into(), enabled: true },
        Startup {
            source: Source::MachineRun,
            key: "FileGuard".into(),
            title: t(lang, "Bảo vệ Tệp", "File Guard"),
            publisher: t(lang, "Bảo mật Đèn", "Lantern Security"),
            path: r"C:\Demo\fileguard.exe".into(),
            enabled: true,
        },
    ];

    for p in &procs {
        if !p.path.is_empty() {
            st.icons.insert(p.path.clone(), None);
        }
    }
    for s in &startup {
        if !s.path.is_empty() {
            st.icons.insert(s.path.clone(), None);
        }
    }

    let proc_count = procs.len() as u32;
    for step in 0..PAST {
        let r = reading_at(step, lang, proc_count);
        st.charts.take(&r);
        st.reading = r;
    }

    st.procs = procs;
    st.startup = Some(startup);
    st.sort_rows();

    // Expand one group without assuming how list::rows builds group keys.
    let first_group = st.rows.iter().find_map(|r| match &r.role {
        Role::Group { key, .. } => Some(key.clone()),
        _ => None,
    });
    if let Some(key) = first_group {
        st.view.open.insert(key);
    }
    st.sort_rows();
    st.chosen = match page {
        Page::Details => Some(RowKey::Process(Id { pid: 1002, start: 133_800_000_000_000_000 + 1002 })),
        Page::Services => Some(RowKey::Service("SoundAgent".into())),
        Page::Processes => st.rows.iter().find(|r| matches!(r.role, Role::Process)).and_then(state::key),
        _ => None,
    };
    if page == Page::Details {
        st.orders.insert(page, (4, false));
        st.sort_rows();
    }
    st
}

/// Puts what a picture is about over the page.
pub fn over(st: &mut State, what: &str) {
    match what {
        "question" => {
            st.ask = st.procs.iter().find(|p| p.critical).map(|p| Ask { todo: Todo::End, title: p.title.clone(), ids: vec![p.id], critical: true, system: true });
        }
        "service" => {
            st.ask = st.service().map(|s| (s.title.clone(), s.name.clone(), s.pid)).map(|(title, name, pid)| Ask {
                todo: Todo::Service(Verb::Stop, name, pid),
                title,
                ids: vec![],
                critical: false,
                system: false,
            });
        }
        "menu" => st.menu = st.target().map(|t| Menu { at: (430.0, 250.0), items: table::menu_of(st, &t) }),
        "priority" => {
            let items = Priority::ALL.map(|p| Item { ticked: p == Priority::Normal, ..Item::new(crate::lines::priority(st, p), Act::Priority(p), true) }).into();
            st.menu = Some(Menu { at: (520.0, 100.0), items });
        }
        "run" => st.run = Some(RunBox { text: "notepad".into(), admin: false }),
        "gpu" => st.metric = Metric::Gpu(1),
        _ => {}
    }
}
