//! Performance page: metric cards on the left, live charts and facts on the right.
use crate::state::{Act, Metric, State};
use crate::ui::{Ui, RADIUS};
use smooth_compose::Align;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::borrow::Cow;
use tasks_core::history::{self, Ring};
use tasks_core::text;

const GAP: f32 = 12.0;
const CARD_H: f32 = 60.0;
const CARD_GAP: f32 = 2.0;
const HEADER_H: f32 = 30.0;
const CHART_MIN: f32 = 120.0;
const BARS_MIN_H: f32 = 90.0;
const FACT_H: f32 = 42.0;
const FACT_GAP: f32 = 10.0;
const FACT_MIN_W: f32 = 130.0;
const DISK_SPLIT_MIN: f32 = 226.0;
const NET_FLOOR: f32 = 100_000.0;
const DISK_FLOOR: f32 = 1_000_000.0;

/// What it is, its name and value, and one or two lines for its small chart.
type Item = (Metric, String, String, Vec<f32>, Option<Vec<f32>>);

struct Fact {
    label: Cow<'static, str>,
    value: String,
}

struct Series<'a> {
    values: &'a [f32],
    color: Color,
    fill: bool,
}

struct Legend<'a> {
    label: &'a str,
    color: Color,
}

pub fn draw(ui: &mut Ui, head: Rect, mut r: Rect) {
    super::head::draw(ui, head, ui.t("Hiệu năng", "Performance"), None);

    let list_w = if r.w < 620.0 { 150.0 } else { 200.0 };
    let left = r.cut_left(list_w);
    r.cut_left(16.0);

    let chosen = resolve_metric(ui.st);
    draw_list(ui, left, &chosen);
    draw_detail(ui, r, &chosen);
}

fn resolve_metric(st: &State) -> Metric {
    match &st.metric {
        Metric::Cpu => Metric::Cpu,
        Metric::Memory => Metric::Memory,
        Metric::Disk(i) if st.reading.disks.iter().any(|d| d.index == *i) => Metric::Disk(*i),
        Metric::Net(name) if st.reading.nets.iter().any(|n| n.name == *name) => Metric::Net(name.clone()),
        Metric::Gpu(luid) if st.reading.gpus.iter().any(|g| g.luid == *luid) => Metric::Gpu(*luid),
        _ => Metric::Cpu,
    }
}

fn draw_list(ui: &mut Ui, mut area: Rect, chosen: &Metric) {
    let lang = ui.st.lang;
    let rd = &ui.st.reading;

    let mut items: Vec<Item> = Vec::with_capacity(2 + rd.disks.len() + rd.nets.len());
    items.push((Metric::Cpu, "CPU".into(), text::percent(rd.cpu, lang), ui.st.charts.cpu.scaled(100.0), None));
    let mem_value = format!("{} / {}", text::bytes(rd.memory_used, lang), text::bytes(rd.memory_total, lang));
    items.push((Metric::Memory, ui.t("Bộ nhớ", "Memory").into(), mem_value, ui.st.charts.memory.scaled(100.0), None));
    for d in &rd.disks {
        let name = format!("{} {}", ui.t("Ổ đĩa", "Disk"), d.index);
        let vals = ui.st.charts.disks.get(&d.index).map(|c| c[0].scaled(100.0)).unwrap_or_default();
        items.push((Metric::Disk(d.index), name, text::percent(d.active, lang), vals, None));
    }
    for n in &rd.nets {
        let value = format!("↓{} ↑{}", text::rate(n.down, lang), text::rate(n.up, lang));
        let (down, up) = match ui.st.charts.nets.get(&n.name) {
            Some(c) => {
                let top = history::ceiling(c[0].max().max(c[1].max()), NET_FLOOR);
                (c[0].scaled(top), Some(c[1].scaled(top)))
            }
            None => (Vec::new(), None),
        };
        items.push((Metric::Net(n.name.clone()), n.name.clone(), value, down, up));
    }

    for (i, g) in rd.gpus.iter().enumerate() {
        let vals = ui.st.charts.gpus.get(&g.luid).map(|c| c.scaled(100.0)).unwrap_or_default();
        items.push((Metric::Gpu(g.luid), format!("GPU {i}"), text::percent(g.busy, lang), vals, None));
    }

    for (idx, (metric, name, value, primary, secondary)) in items.into_iter().enumerate() {
        if area.h < CARD_H {
            break;
        }
        if idx > 0 {
            if area.h < CARD_GAP + CARD_H {
                break;
            }
            area.cut_top(CARD_GAP);
        }
        let card = area.cut_top(CARD_H);
        let selected = *chosen == metric;
        let act = Act::Metric(metric);
        // No box around the ones that are not chosen.
        if selected {
            ui.chosen(card, RADIUS);
        } else {
            ui.glow(card, RADIUS, &act);
        }

        let mut inner = card.inset(12.0, 9.0);
        let spark = inner.cut_right(56.0);
        let spark = rect(spark.x, spark.cy() - 14.0, 56.0, 28.0);
        inner.cut_right(8.0);

        ui.p.chart(spark, &primary, 1.5, ui.pal.accent, true);
        if let Some(sec) = &secondary {
            ui.p.chart(spark, sec, 1.5, ui.pal.warn, false);
        }

        let name_r = inner.cut_top(22.0);
        ui.text(&name, name_r, 13.0, 500, ui.pal.text, Align::Left);
        ui.text(&value, inner, 12.0, 400, ui.pal.dim, Align::Left);
        ui.spot_as(card, RADIUS, act, &name, crate::ui::Role::Item(selected));
    }
}

fn draw_detail(ui: &Ui, mut r: Rect, chosen: &Metric) {
    if r.w < 120.0 || r.h < HEADER_H + 60.0 {
        return;
    }
    let lang = ui.st.lang;
    let rd = &ui.st.reading;

    let (title, subtitle) = match chosen {
        Metric::Cpu => ("CPU".to_string(), rd.cpu_name.clone()),
        Metric::Memory => (ui.t("Bộ nhớ", "Memory").to_string(), text::bytes(rd.memory_total, lang)),
        Metric::Disk(i) => (format!("{} {}", ui.t("Ổ đĩa", "Disk"), i), String::new()),
        Metric::Net(name) => (name.clone(), String::new()),
        Metric::Gpu(luid) => rd.gpus.iter().enumerate().find(|(_, g)| g.luid == *luid).map(|(i, g)| (format!("GPU {i}"), g.name.clone())).unwrap_or_default(),
    };

    let mut head = r.cut_top(HEADER_H);
    if !subtitle.is_empty() {
        let max_sub = head.w * 0.6;
        let sub_w = ui.p.measure(&subtitle, 13.0, 400).min(max_sub);
        let sub_r = head.cut_right(sub_w);
        head.cut_right(12.0);
        ui.text(&subtitle, sub_r, 13.0, 400, ui.pal.dim, Align::Right);
    }
    ui.text(&title, head, 17.0, 500, ui.pal.text, Align::Left);
    r.cut_top(8.0);

    let facts = build_facts(ui, chosen);
    let cols = (((r.w + GAP) / (FACT_MIN_W + GAP)).floor().max(1.0) as usize).min(facts.len().max(1));
    let rows = facts.len().div_ceil(cols);
    let facts_h = rows as f32 * FACT_H + rows.saturating_sub(1) as f32 * FACT_GAP;

    let show_facts = !facts.is_empty() && r.h >= CHART_MIN + GAP + facts_h;
    let after_facts = if show_facts { r.h - facts_h - GAP } else { r.h };
    let show_bars = matches!(chosen, Metric::Cpu) && show_facts && !rd.cores.is_empty() && after_facts >= CHART_MIN + GAP + BARS_MIN_H;

    let bars_rect = if show_bars {
        let b = r.cut_bottom(BARS_MIN_H);
        r.cut_bottom(GAP);
        Some(b)
    } else {
        None
    };

    let facts_rect = if show_facts {
        let f = r.cut_bottom(facts_h);
        r.cut_bottom(GAP);
        Some(f)
    } else {
        None
    };

    match chosen {
        Metric::Cpu => {
            let vals = ui.st.charts.cpu.scaled(100.0);
            draw_chart_card(ui, r, &[Series { values: &vals, color: ui.pal.accent, fill: true }], &[], Some(&text::percent(100.0, lang)));
        }
        Metric::Memory => {
            let vals = ui.st.charts.memory.scaled(100.0);
            draw_chart_card(ui, r, &[Series { values: &vals, color: ui.pal.accent, fill: true }], &[], Some(&text::percent(100.0, lang)));
        }
        Metric::Gpu(luid) => {
            let vals = ui.st.charts.gpus.get(luid).map(|c| c.scaled(100.0)).unwrap_or_default();
            draw_chart_card(ui, r, &[Series { values: &vals, color: ui.pal.accent, fill: true }], &[], Some(&text::percent(100.0, lang)));
        }
        Metric::Disk(i) => {
            let rings = ui.st.charts.disks.get(i);
            let active = rings.map(|c| c[0].scaled(100.0)).unwrap_or_default();
            if r.h >= DISK_SPLIT_MIN {
                let lower_h = ((r.h - 10.0) * 0.40).clamp(96.0, 160.0);
                let lower = r.cut_bottom(lower_h);
                r.cut_bottom(10.0);
                draw_chart_card(ui, r, &[Series { values: &active, color: ui.pal.accent, fill: true }], &[], Some(&text::percent(100.0, lang)));
                draw_throughput_card(ui, lower, rings.map(|c| (&c[1], &c[2])), DISK_FLOOR, ("↓ Đọc", "↓ Read"), ("↑ Ghi", "↑ Write"));
            } else {
                draw_chart_card(ui, r, &[Series { values: &active, color: ui.pal.accent, fill: true }], &[], Some(&text::percent(100.0, lang)));
            }
        }
        Metric::Net(name) => {
            let rings = ui.st.charts.nets.get(name).map(|c| (&c[0], &c[1]));
            draw_throughput_card(ui, r, rings, NET_FLOOR, ("↓ Nhận", "↓ Received"), ("↑ Gửi", "↑ Sent"));
        }
    }

    if let Some(fr) = facts_rect {
        draw_facts(ui, fr, &facts, cols);
    }
    if let Some(br) = bars_rect {
        draw_cores(ui, br, &rd.cores);
    }
}

fn draw_throughput_card(ui: &Ui, r: Rect, rings: Option<(&Ring, &Ring)>, floor: f32, first: (&str, &str), second: (&str, &str)) {
    let (a, b, top) = match rings {
        Some((r1, r2)) => {
            let top = history::ceiling(r1.max().max(r2.max()), floor);
            (r1.scaled(top), r2.scaled(top), top)
        }
        None => (Vec::new(), Vec::new(), floor),
    };
    let top_label = text::rate(top as u64, ui.st.lang);
    let legend = [Legend { label: ui.t(first.0, first.1), color: ui.pal.accent }, Legend { label: ui.t(second.0, second.1), color: ui.pal.warn }];
    let series = [Series { values: &a, color: ui.pal.accent, fill: true }, Series { values: &b, color: ui.pal.warn, fill: false }];
    draw_chart_card(ui, r, &series, &legend, Some(&top_label));
}

fn draw_chart_card(ui: &Ui, card: Rect, series: &[Series], legend: &[Legend], top_label: Option<&str>) {
    ui.card(card);
    let pad_y = if card.h < 110.0 { 10.0 } else { 12.0 };
    let mut inner = card.inset(16.0, pad_y);

    if !legend.is_empty() || top_label.is_some() {
        let mut top = inner.cut_top(16.0);
        if let Some(label) = top_label {
            let w = ui.p.measure(label, 11.0, 400).min(top.w * 0.5);
            let lr = top.cut_right(w);
            ui.text(label, lr, 11.0, 400, ui.pal.dim, Align::Right);
        }
        for item in legend {
            let w = ui.p.measure(item.label, 11.0, 400) + 16.0;
            if top.w < w {
                break;
            }
            let lr = top.cut_left(w);
            ui.text(item.label, lr, 11.0, 400, item.color, Align::Left);
        }
        inner.cut_top(6.0);
    }

    let mut foot = inner.cut_bottom(16.0);
    inner.cut_bottom(4.0);

    for i in 1..=3 {
        let y = inner.y + inner.h * (i as f32 / 4.0);
        ui.hairline(inner.x, y, inner.w);
    }

    if inner.w > 1.0 && inner.h > 1.0 {
        for s in series {
            ui.p.chart(inner, s.values, 2.0, s.color, s.fill);
        }
    }

    let left_w = foot.w * 0.5;
    let left_r = foot.cut_left(left_w);
    ui.text(ui.t("60 giây", "60 seconds"), left_r, 11.0, 400, ui.pal.dim, Align::Left);
    ui.text(ui.t("Bây giờ", "Now"), foot, 11.0, 400, ui.pal.dim, Align::Right);
}

fn build_facts(ui: &Ui, chosen: &Metric) -> Vec<Fact> {
    let lang = ui.st.lang;
    let rd = &ui.st.reading;
    match chosen {
        Metric::Cpu => vec![
            Fact { label: ui.t("Sử dụng", "Utilization").into(), value: text::percent(rd.cpu, lang) },
            Fact { label: ui.t("Tiến trình", "Processes").into(), value: text::count(u64::from(rd.processes), lang) },
            Fact { label: ui.t("Luồng", "Threads").into(), value: text::count(u64::from(rd.threads), lang) },
            Fact { label: ui.t("Handle", "Handles").into(), value: text::count(u64::from(rd.handles), lang) },
            Fact { label: ui.t("Thời gian chạy", "Uptime").into(), value: text::uptime(rd.uptime, lang) },
            Fact { label: ui.t("Bộ xử lý", "Processors").into(), value: text::count(rd.cores.len() as u64, lang) },
        ],
        Metric::Memory => vec![
            Fact { label: ui.t("Đang dùng", "In use").into(), value: text::bytes(rd.memory_used, lang) },
            Fact { label: ui.t("Khả dụng", "Available").into(), value: text::bytes(rd.memory_total.saturating_sub(rd.memory_used), lang) },
            Fact { label: ui.t("Bộ nhớ đệm", "Cached").into(), value: text::bytes(rd.cached, lang) },
            Fact { label: ui.t("Đã cấp phát", "Committed").into(), value: format!("{} / {}", text::bytes(rd.committed, lang), text::bytes(rd.commit_limit, lang)) },
        ],
        Metric::Disk(i) => rd.disks.iter().find(|d| d.index == *i).map_or_else(Vec::new, |d| {
            vec![
                Fact { label: ui.t("Hoạt động", "Active time").into(), value: text::percent(d.active, lang) },
                Fact { label: ui.t("Tốc độ đọc", "Read").into(), value: text::rate(d.read, lang) },
                Fact { label: ui.t("Tốc độ ghi", "Write").into(), value: text::rate(d.write, lang) },
            ]
        }),
        Metric::Gpu(luid) => rd.gpus.iter().find(|g| g.luid == *luid).map_or_else(Vec::new, |g| {
            let of = |(used, all): (u64, u64)| if all > 0 { format!("{} / {}", text::bytes(used, lang), text::bytes(all, lang)) } else { text::bytes(used, lang) };
            let mut facts = vec![
                Fact { label: ui.t("Sử dụng", "Utilization").into(), value: text::percent(g.busy, lang) },
                Fact { label: ui.t("Bộ nhớ riêng", "Dedicated memory").into(), value: of(g.dedicated) },
                Fact { label: ui.t("Bộ nhớ chung", "Shared memory").into(), value: of(g.shared) },
            ];
            // Always the same ones first, so that they do not change places every second.
            for kind in ["3D", "VideoDecode", "Copy"] {
                if let Some((_, v)) = g.engines.iter().find(|(k, _)| k == kind) {
                    facts.push(Fact { label: engine(ui, kind).into(), value: text::percent(*v, lang) });
                }
            }
            facts
        }),
        Metric::Net(name) => rd.nets.iter().find(|n| n.name == *name).map_or_else(Vec::new, |n| {
            vec![Fact { label: ui.t("Nhận", "Received").into(), value: text::rate(n.down, lang) }, Fact { label: ui.t("Gửi", "Sent").into(), value: text::rate(n.up, lang) }]
        }),
    }
}

/// What a part of a graphics card does, in words.
fn engine(ui: &Ui, kind: &str) -> String {
    match kind {
        "Copy" => ui.t("Sao chép", "Copy"),
        "VideoDecode" => ui.t("Giải mã video", "Video decode"),
        "VideoEncode" => ui.t("Mã hóa video", "Video encode"),
        "VideoProcessing" => ui.t("Xử lý video", "Video processing"),
        "" => ui.t("Khác", "Other"),
        other => other,
    }
    .to_string()
}

fn draw_facts(ui: &Ui, mut r: Rect, facts: &[Fact], cols: usize) {
    for (row_idx, chunk) in facts.chunks(cols).enumerate() {
        if row_idx > 0 {
            r.cut_top(FACT_GAP);
        }
        let row_r = r.cut_top(FACT_H);
        let cells = row_r.columns(cols, GAP);
        for (fact, mut cell) in chunk.iter().zip(cells) {
            let lbl = cell.cut_top(16.0);
            ui.text(&fact.label, lbl, 12.0, 400, ui.pal.dim, Align::Left);
            ui.text(&fact.value, cell, 16.0, 500, ui.pal.text, Align::Left);
        }
    }
}

fn draw_cores(ui: &Ui, card: Rect, cores: &[f32]) {
    ui.card(card);
    let mut inner = card.inset(16.0, 12.0);
    let head = inner.cut_top(18.0);
    ui.text(ui.t("Từng nhân", "Per processor"), head, 13.0, 500, ui.pal.text, Align::Left);
    inner.cut_top(8.0);

    if cores.is_empty() || inner.h <= 2.0 {
        return;
    }
    let gap = 6.0;
    let bars = inner.columns(cores.len(), gap);
    for (bar, load) in bars.into_iter().zip(cores) {
        if bar.w < 2.0 {
            continue;
        }
        ui.p.fill(bar, 3.0, ui.pal.track);
        if ui.st.look.contrast {
            ui.p.stroke(bar, 3.0, 1.0, ui.pal.line);
        }
        let frac = (*load / 100.0).clamp(0.0, 1.0);
        let h = bar.h * frac;
        if h > 0.5 {
            ui.p.fill(rect(bar.x, bar.bottom() - h, bar.w, h), 3.0, ui.pal.accent);
        }
    }
}
