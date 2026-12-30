//! The System panel (mimi-1.2: sysmon.ts, sysmon-util.ts). mimi-core samples once a second, and only between
//! sysmon_start and sysmon_stop: the sampler starts when the panel shows and stops when it goes.

use super::{Ctx, Def};
use crate::backend::Backend;
use crate::{PanelWindow, SystemData};
use mimi_core::events::Emit;
use mimi_core::sysmon;
use serde_json::Value;
use slint::ComponentHandle;
use std::cell::RefCell;
use std::collections::VecDeque;

pub const DEF: Def = Def { start, fill, event, closed, ..Def::NONE };

/// Seconds of CPU history in the chart.
const SAMPLES: usize = 60;
const W: f64 = 286.0;
const H: f64 = 64.0;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Look {
    cpu: u8,
    ram_used: u64,
    ram_total: u64,
    down: u64,
    up: u64,
    disk: Option<u8>,
    gpu: Option<u8>,
}

#[derive(Default)]
struct State {
    emit: Option<Emit>,
    on: bool,
    cpu: VecDeque<u8>,
    last: Option<Look>,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

fn start(backend: &Backend) {
    STATE.with_borrow_mut(|s| s.emit = Some(backend.emit.clone()));
}

/// Test pictures only (a scratch run): made-up numbers instead of the sampler.
fn fake() -> Option<String> {
    let testing = std::env::var_os("MIMI_SCRATCH").is_some() || std::env::args().any(|a| a == "--no-input" || a == "--off-screen");
    std::env::var("MIMI_SYSMON_FAKE").ok().filter(|_| testing)
}

fn fake_looks(scene: &str) -> Vec<Look> {
    const GB: u64 = 1 << 30;
    let count = match scene {
        "first" => return Vec::new(),
        "one" => 1,
        _ => SAMPLES,
    };
    (0..count as u64)
        .map(|i| {
            let wave = ((i as f64 / 5.0).sin() * 28.0 + 40.0 + (i % 7) as f64 * 3.0) as u8;
            let big = scene == "big";
            Look {
                cpu: if big { 100 } else { wave },
                ram_used: if big { 1023 * GB } else { 11 * GB + GB / 5 },
                ram_total: if big { 1024 * GB } else { 32 * GB - GB / 5 },
                down: if big { 9_999 << 20 } else { 3_456_789 },
                up: if big { (1 << 20) - 1 } else { 48_000 },
                disk: (scene != "nocounters").then_some(if big { 100 } else { 7 }),
                gpu: (scene != "nocounters" && scene != "nogpu").then_some(if big { 100 } else { 34 }),
            }
        })
        .collect()
}

/// Starts the sampler; a second call does nothing.
fn run() {
    let Some(emit) = STATE.with_borrow_mut(|s| {
        if s.on {
            return None;
        }
        (s.on, s.last) = (true, None);
        s.cpu.clear();
        s.emit.clone()
    }) else {
        return;
    };
    match fake() {
        Some(scene) => STATE.with_borrow_mut(|s| fake_looks(&scene).into_iter().for_each(|l| push(s, l))),
        None => sysmon::sysmon_start(&emit),
    }
}

fn closed() {
    STATE.with_borrow_mut(|s| {
        s.on = false;
        s.last = None;
        s.cpu = VecDeque::new();
    });
    sysmon::sysmon_stop();
}

fn push(s: &mut State, look: Look) {
    if s.cpu.len() == SAMPLES {
        s.cpu.pop_front();
    }
    s.cpu.push_back(look.cpu);
    s.last = Some(look);
}

fn parse(v: &Value) -> Option<Look> {
    let n = |k: &str| v[k].as_u64();
    let pct = |k: &str| n(k).map(|p| p.min(100) as u8);
    Some(Look { cpu: pct("cpu")?, ram_used: n("ram_used")?, ram_total: n("ram_total")?, down: n("down")?, up: n("up")?, disk: pct("disk"), gpu: pct("gpu") })
}

/// Only here does the history grow: fill runs on every core event.
fn event(name: &str, value: &Value) {
    if name == "sysmon"
        && let Some(look) = parse(value)
    {
        STATE.with_borrow_mut(|s| {
            // A late look after the panel closed.
            if s.on {
                push(s, look);
            }
        });
    }
}

/// 1234567.8 with `decimals` places, as the language writes it: 1,234,567.8 / 1 234 567,8 / 1.234.567,8.
fn number(n: f64, decimals: usize, words: i32) -> String {
    let text = format!("{n:.decimals$}");
    let (whole, frac) = text.split_once('.').unwrap_or((&text, ""));
    let (group, point) = match words {
        1 => ('\u{a0}', ','),
        2 => ('.', ','),
        _ => (',', '.'),
    };
    // Russian groups from five digits on (ru-RU).
    let least = if words == 1 { 4 } else { 3 };
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        let left = whole.len() - i;
        if i > 0 && left % 3 == 0 && whole.len() > least {
            out.push(group);
        }
        out.push(c);
    }
    if !frac.is_empty() {
        out.push(point);
        out.push_str(frac);
    }
    out
}

/// Bytes per second as KB below 1 MB, else MB (1024 steps); true: MB.
fn rate(bytes: u64, words: i32) -> (String, bool) {
    if bytes < 1 << 20 { (number((bytes as f64 / 1024.0).round(), 0, words), false) } else { (number(bytes as f64 / 1048576.0, 1, words), true) }
}

/// "11.2 / 31.8"
fn memory(used: u64, total: u64, words: i32) -> String {
    let g = |b: u64| number(b as f64 / f64::from(1u32 << 30), 1, words);
    format!("{} / {}", g(used), g(total))
}

/// The CPU line and the area under it: newest at the right edge, 0 % at the bottom.
fn chart(cpu: &VecDeque<u8>) -> (String, String) {
    let pad = 2.0;
    let point = |i: usize, v: u8| {
        let x = (SAMPLES - cpu.len() + i) as f64 / (SAMPLES - 1) as f64 * W;
        (x, pad + (1.0 - f64::from(v.min(100)) / 100.0) * (H - 2.0 * pad))
    };
    let points: Vec<(f64, f64)> = cpu.iter().enumerate().map(|(i, v)| point(i, *v)).collect();
    // One look has no line yet.
    if points.len() < 2 {
        return Default::default();
    }
    let mut line = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        line += &format!("{}{x:.1} {y:.1} ", if i == 0 { "M " } else { "L " });
    }
    let area = format!("{line}L {W:.1} {H:.1} L {:.1} {H:.1} Z", points[0].0);
    (line, area)
}

fn fill(ui: &PanelWindow, ctx: &Ctx) {
    run();
    let d = ui.global::<SystemData>();
    let words = Backend::words(ctx.lang);
    STATE.with_borrow(|s| {
        let (line, area) = chart(&s.cpu);
        d.set_line(line.into());
        d.set_area(area.into());
        let p = s.last;
        let dash = || "–".to_owned();
        let percent = |v: Option<u8>| v.map_or_else(dash, |v| format!("{v}%"));
        let part = |v: Option<u8>| v.map_or(-1.0, |v| f32::from(v) / 100.0);
        d.set_cpu(p.map_or_else(dash, |p| format!("{}%", p.cpu)).into());
        let ram = p.filter(|p| p.ram_total > 0);
        d.set_ram(ram.map_or_else(dash, |p| memory(p.ram_used, p.ram_total, words)).into());
        d.set_ram_part(ram.map_or(-1.0, |p| (p.ram_used as f64 / p.ram_total as f64) as f32));
        let (down, down_mb) = p.map_or_else(|| (dash(), false), |p| rate(p.down, words));
        let (up, up_mb) = p.map_or_else(|| (dash(), false), |p| rate(p.up, words));
        d.set_down(down.into());
        d.set_down_mb(down_mb);
        d.set_up(up.into());
        d.set_up_mb(up_mb);
        d.set_disk(percent(p.and_then(|p| p.disk)).into());
        d.set_gpu(percent(p.and_then(|p| p.gpu)).into());
        d.set_disk_part(part(p.and_then(|p| p.disk)));
        d.set_gpu_part(part(p.and_then(|p| p.gpu)));
        // Windows gave no counter: the box goes. Before the first look both stand with a dash.
        d.set_has_disk(p.is_none_or(|p| p.disk.is_some()));
        d.set_has_gpu(p.is_none_or(|p| p.gpu.is_some()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rates_use_kb_below_one_mb_and_mb_above() {
        assert_eq!(rate(0, 0), ("0".into(), false));
        assert_eq!(rate(512 * 1024, 0), ("512".into(), false));
        assert_eq!(rate((1 << 20) - 1, 0), ("1,024".into(), false));
        assert_eq!(rate(3 << 19, 0), ("1.5".into(), true));
        assert_eq!(rate(5 << 19, 1), ("2,5".into(), true));
        assert_eq!(number(1024.0, 0, 1), "1024");
        assert_eq!(number(12345.0, 0, 1), "12\u{a0}345");
        assert_eq!(number(12345.6, 1, 2), "12.345,6");
    }

    #[test]
    fn memory_shows_used_and_total() {
        let gb = |n: f64| (n * 1073741824.0) as u64;
        assert_eq!(memory(gb(11.2), gb(31.8), 0), "11.2 / 31.8");
    }

    #[test]
    fn the_chart_keeps_60_looks_and_puts_the_newest_at_the_right_edge() {
        let mut s = State { on: true, ..State::default() };
        (0..70u8).for_each(|i| push(&mut s, Look { cpu: i, ..Look::default() }));
        assert_eq!((s.cpu.len(), s.cpu[0]), (SAMPLES, 10));
        let (line, area) = chart(&VecDeque::from([0, 150]));
        assert_eq!(line, "M 281.2 62.0 L 286.0 2.0 ");
        assert!(area.ends_with("L 286.0 64.0 L 281.2 64.0 Z"), "{area}");
        assert_eq!(chart(&VecDeque::from([5])).0, "");
        assert_eq!(chart(&VecDeque::new()).0, "");
    }

    #[test]
    fn a_look_is_read_from_the_cores_event_and_counters_may_be_missing() {
        let v = json!({"cpu": 3, "ram_used": 2, "ram_total": 4, "down": 5, "up": 6, "disk": null, "gpu": 7});
        assert_eq!(parse(&v), Some(Look { cpu: 3, ram_used: 2, ram_total: 4, down: 5, up: 6, disk: None, gpu: Some(7) }));
        assert_eq!(parse(&json!({"cpu": 3})), None);
    }

    #[test]
    fn a_late_look_after_the_panel_closed_is_dropped() {
        STATE.with_borrow_mut(|s| {
            s.on = true;
            push(s, Look { cpu: 1, ..Look::default() });
        });
        closed();
        event("sysmon", &json!({"cpu": 3, "ram_used": 2, "ram_total": 4, "down": 5, "up": 6, "disk": 1, "gpu": 1}));
        STATE.with_borrow(|s| assert!(s.last.is_none() && s.cpu.is_empty()));
    }
}
