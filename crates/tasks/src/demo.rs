//! Deterministic sample state for screenshots and layout tests.
use crate::look::Look;
use crate::state::{self, Page, State, PAST};
use tasks_core::list::Role;
use tasks_core::model::{Disk, Id, Kind, Net, Proc, Reading, Source, Startup};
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
    }
}

pub fn state(dark: bool, lang: Lang, page: Page) -> State {
    let mut st = State { page, lang, look: Look::plain(dark), elevated: false, ..Default::default() };

    let cloud_title = t(lang, "Trình duyệt Mây", "Cloud Browser");
    let leaf_title = t(lang, "Ghi chú Lá", "Leaf Notes");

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
    st.chosen = st.rows.iter().find(|r| matches!(r.role, Role::Process)).and_then(state::key);
    st
}
