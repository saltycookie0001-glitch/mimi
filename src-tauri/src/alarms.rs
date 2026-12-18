//! Alarms: saved to alarms.json, checked every second on a Rust thread (so they ring even
//! while the webview is hidden or throttled). Stages: "soon" (10 min), "near" (2 min), "ring".

use crate::audio::{self, AudioCmd};
use crate::calendar::CalEvent;
use chrono::{Datelike, Local, TimeZone};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub mod cmd;

const SOON_MS: i64 = 10 * 60_000;
const NEAR_MS: i64 = 2 * 60_000;
/// A meeting with a link gets a "Join" notice this long before it starts.
const JOIN_MS: i64 = 60_000;
/// After a long sleep of the PC, an alarm still rings if it is at most this late.
const LATE_MS: i64 = 60 * 60_000;

/// True while an alarm rings: Mimi then stays visible, even over full-screen apps.
pub static RINGING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Alarm {
    pub id: String,
    pub label: String,
    /// Next ring time, Unix milliseconds.
    pub at: i64,
    /// Repeat days, 0 = Sunday .. 6 = Saturday. Empty = once.
    #[serde(default)]
    pub days: Vec<u8>,
    /// "manual" or "calendar".
    #[serde(default)]
    pub source: String,
    /// 0 = waiting, 1 = "soon" shown, 2 = "near" shown, 3 = ringing.
    #[serde(default)]
    pub stage: u8,
    /// The planned time before a snooze, so a repeating alarm keeps its own time.
    #[serde(default)]
    pub planned: Option<i64>,
    /// Video-call link of a calendar meeting ("" = none). Checked again by meeting.rs before it opens.
    #[serde(default)]
    pub link: String,
    /// The "Join" notice (1 minute before) was already sent.
    #[serde(default)]
    pub joined: bool,
    /// Switched off by the owner: never warns or rings. Old files without it load as "on".
    #[serde(default)]
    pub off: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct Store {
    alarms: Vec<Alarm>,
    /// Calendar events the owner already dealt with, so a calendar refresh does not bring them back.
    #[serde(default)]
    dismissed: Vec<String>,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Default::default);
static PATH: OnceLock<PathBuf> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();

/// The store; a panic elsewhere must never stop all alarms, so a poisoned lock is still used.
fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(|e| e.into_inner())
}

/// True when an alarm rings in at most `within_ms` (a warning or a ring is on screen).
pub fn due_within(within_ms: i64) -> bool {
    let now = now_ms();
    store().alarms.iter().any(|a| !a.off && a.at - now <= within_ms)
}

pub fn now_ms() -> i64 {
    Local::now().timestamp_millis()
}

fn save(s: &Store) {
    if let Some(p) = PATH.get() {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Write a temp file, then rename it: a crash mid-write cannot destroy the alarms.
        if let Ok(json) = serde_json::to_string_pretty(s) {
            let tmp = p.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, p);
            }
        }
    }
}

/// Saves, sends the new list to the UI, and updates RINGING and the volume boost.
fn changed(s: &Store) {
    save(s);
    let ringing = s.alarms.iter().any(|a| a.stage == 3);
    if RINGING.swap(ringing, Ordering::SeqCst) && !ringing {
        audio::send(AudioCmd::Restore);
    }
    if let Some(app) = APP.get() {
        let _ = app.emit("alarms", &s.alarms);
    }
}

/// The next time at the same local clock time on one of `days`, after now.
fn next_on_days(planned: i64, days: &[u8]) -> Option<i64> {
    let base = Local.timestamp_millis_opt(planned).single()?;
    let now = Local::now();
    let start = base.date_naive().max(now.date_naive());
    (0..8).find_map(|i| {
        let d = start + chrono::Days::new(i);
        if !days.contains(&(d.weekday().num_days_from_sunday() as u8)) {
            return None;
        }
        let n = d.and_time(base.time());
        // A time in the spring-forward gap (02:30 that day does not exist) rings 1 hour later.
        let t = n.and_local_timezone(Local).earliest().or_else(|| (n + chrono::Duration::hours(1)).and_local_timezone(Local).earliest())?;
        (t > now).then(|| t.timestamp_millis())
    })
}

/// Finishes the ringing (or a future) alarm: a repeating one moves to its next day,
/// a calendar one is remembered as done, a one-time one is removed.
fn finish(s: &mut Store, idx: usize) {
    let a = &mut s.alarms[idx];
    if !a.days.is_empty()
        && let Some(next) = next_on_days(a.planned.unwrap_or(a.at), &a.days)
    {
        a.at = next;
        a.stage = 0;
        a.planned = None;
        return;
    }
    let a = s.alarms.remove(idx);
    if a.source == "calendar" {
        s.dismissed.push(a.id);
    }
}

pub fn spawn(app: &AppHandle) {
    if let Ok(dir) = app.path().app_config_dir() {
        let p = dir.join("alarms.json");
        if let Ok(text) = std::fs::read_to_string(&p) {
            match serde_json::from_str::<Store>(&text) {
                Ok(mut st) => {
                    // An alarm that rang when Mimi closed: check it again (ring, or report it missed).
                    for a in st.alarms.iter_mut().filter(|a| a.stage == 3) {
                        a.stage = 2;
                    }
                    *store() = st;
                }
                // Keep a damaged file for repair instead of writing an empty list over it.
                Err(e) => {
                    eprintln!("mimi: alarms.json is damaged ({e}); kept as alarms.json.bak");
                    let _ = std::fs::rename(&p, p.with_extension("json.bak"));
                }
            }
        }
        let _ = PATH.set(p);
    }
    let _ = APP.set(app.clone());
    let app = app.clone();
    std::thread::spawn(move || loop {
        tick(&app);
        std::thread::sleep(Duration::from_secs(1));
    });
}

/// True once, in the last minute before a calendar meeting that has a link.
fn join_due(left: i64, has_link: bool, joined: bool) -> bool {
    has_link && !joined && left > 0 && left <= JOIN_MS
}

/// 0 = waiting, 1 = "soon" (10 min), 2 = "near" (2 min), 3 = ring, from the time left in ms.
fn stage_for(left: i64) -> u8 {
    if left <= 0 { 3 } else if left <= NEAR_MS { 2 } else if left <= SOON_MS { 1 } else { 0 }
}

/// Snooze: ring again in `minutes` (1 to 30), straight to the "near" stage (no new 10/2-minute warnings).
fn snooze_alarm(a: &mut Alarm, now: i64, minutes: u32) {
    a.planned.get_or_insert(a.at);
    a.at = now + minutes.clamp(1, 30) as i64 * 60_000;
    a.stage = 2;
    a.joined = false; // the second ring offers Join again
}

fn tick(app: &AppHandle) {
    let mut s = store();
    let now = now_ms();
    let mut events = vec![];
    let mut dirty = false;
    let mut i = 0;
    while i < s.alarms.len() {
        let a = &mut s.alarms[i];
        if a.off {
            i += 1;
            continue;
        }
        let left = a.at - now;
        if join_due(left, !a.link.is_empty() && a.source == "calendar", a.joined) {
            a.joined = true;
            events.push(("join", a.clone()));
            dirty = true;
        }
        let stage = stage_for(left);
        if stage > a.stage {
            if stage == 3 && left < -LATE_MS {
                // Far too late (the PC was off or asleep): do not ring, but tell the owner.
                events.push(("missed", a.clone()));
                finish(&mut s, i);
                dirty = true;
                continue;
            }
            a.stage = stage;
            events.push((["", "soon", "near", "ring"][stage as usize], a.clone()));
            dirty = true;
        }
        i += 1;
    }
    if events.iter().any(|(st, _)| *st == "ring") {
        audio::send(AudioCmd::Boost);
    }
    if dirty {
        changed(&s);
    }
    drop(s);
    for (stage, alarm) in events {
        let _ = app.emit("alarm", serde_json::json!({ "stage": stage, "alarm": alarm }));
    }
}

/// The video-call link of an alarm (for meeting_join).
pub fn link_of(id: &str) -> Option<String> {
    store().alarms.iter().find(|a| a.id == id && a.source == "calendar").map(|a| a.link.clone()).filter(|l| !l.is_empty())
}

/// Replaces the calendar alarms with fresh events from the calendar.
pub fn set_calendar(events: Vec<CalEvent>) {
    crate::meeting::remember(&events);
    let mut s = store();
    let ids: Vec<&String> = events.iter().map(|e| &e.id).collect();
    s.dismissed.retain(|d| ids.contains(&d));
    // Keep a calendar alarm that rings or is snoozed, even when its event left the window.
    s.alarms.retain(|a| a.source != "calendar" || a.stage == 3 || a.planned.is_some() || ids.contains(&&a.id));
    for CalEvent { id, title: label, at, link } in &events {
        if s.dismissed.contains(id) || at - now_ms() < -LATE_MS {
            continue;
        }
        match s.alarms.iter_mut().find(|a| &a.id == id) {
            Some(a) if a.stage == 3 => {}
            Some(a) => {
                if a.at != *at && a.planned.is_none() {
                    a.at = *at;
                    a.stage = 0;
                    a.joined = false; // moved meeting: offer Join again
                }
                a.label = label.clone();
                a.link = link.clone();
            }
            None => s.alarms.push(Alarm {
                id: id.clone(),
                label: label.clone(),
                at: *at,
                days: vec![],
                source: "calendar".into(),
                stage: 0,
                planned: None,
                link: link.clone(),
                joined: false,
                off: false,
            }),
        }
    }
    s.alarms.sort_by_key(|a| a.at);
    changed(&s);
}

#[tauri::command]
pub fn alarms_list() -> Vec<Alarm> {
    store().alarms.clone()
}

#[tauri::command]
pub fn alarm_add(label: String, at: i64, days: Vec<u8>) -> Result<Alarm, String> {
    let label: String = label.trim().chars().take(80).collect();
    if at < now_ms() - 60_000 {
        return Err("That time has passed.".into());
    }
    let days: Vec<u8> = days.into_iter().filter(|d| *d < 7).collect();
    let mut rnd = [0u8; 6];
    let _ = getrandom::fill(&mut rnd);
    let id = format!("m{}", rnd.iter().map(|b| format!("{b:02x}")).collect::<String>());
    let alarm = Alarm { id, label: if label.is_empty() { "Alarm".into() } else { label }, at, days, source: "manual".into(), stage: 0, planned: None, link: String::new(), joined: false, off: false };
    let mut s = store();
    s.alarms.push(alarm.clone());
    s.alarms.sort_by_key(|a| a.at);
    changed(&s);
    Ok(alarm)
}

/// "I'm going!" on a ringing alarm, or × on a future one.
#[tauri::command]
pub fn alarm_done(id: String) {
    let mut s = store();
    if let Some(i) = s.alarms.iter().position(|a| a.id == id) {
        finish(&mut s, i);
        changed(&s);
    }
}

/// Deletes an alarm and its repeats (× on a repeating alarm).
#[tauri::command]
pub fn alarm_delete(id: String) {
    let mut s = store();
    if let Some(i) = s.alarms.iter().position(|a| a.id == id) {
        let a = s.alarms.remove(i);
        if a.source == "calendar" {
            s.dismissed.push(a.id);
        }
        changed(&s);
    }
}

#[tauri::command]
pub fn alarm_snooze(id: String, minutes: u32) {
    let mut s = store();
    if let Some(a) = s.alarms.iter_mut().find(|a| a.id == id) {
        snooze_alarm(a, now_ms(), minutes);
        changed(&s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_offer_comes_once_in_the_last_minute() {
        assert!(join_due(59_000, true, false));
        assert!(join_due(1, true, false));
        assert!(!join_due(61_000, true, false)); // too early
        assert!(!join_due(0, true, false)); // already started: only the ring
        assert!(!join_due(-5_000, true, false));
        assert!(!join_due(30_000, true, true)); // already sent
        assert!(!join_due(30_000, false, false)); // no link
    }

    #[test]
    fn snooze_rings_again_after_the_minutes() {
        let now = 1_000_000_000;
        let mut a = Alarm { id: "x".into(), label: "x".into(), at: now - 5_000, days: vec![1], source: "manual".into(), stage: 3, planned: None, link: String::new(), joined: true, off: false };
        snooze_alarm(&mut a, now, 5);
        assert_eq!((a.at, a.stage, a.planned, a.joined), (now + 300_000, 2, Some(now - 5_000), false));
        assert!(stage_for(a.at - now) <= a.stage); // tick sends nothing: stage 3 is needed to ring
        assert!(stage_for(a.at - (now + 299_999)) <= a.stage);
        assert_eq!(stage_for(a.at - (now + 300_000)), 3); // 5 min later it rings again
        assert_eq!(stage_for(10 * 60_000 + 1), 0);
        assert_eq!(stage_for(10 * 60_000), 1);
        snooze_alarm(&mut a, now, 99); // limit 30 min
        assert_eq!(a.at, now + 30 * 60_000);
    }

    #[test]
    fn old_alarms_file_without_link_fields_loads() {
        let old = r#"{"alarms":[{"id":"a","label":"x","at":5,"days":[],"source":"calendar","stage":0,"planned":null}],"dismissed":[]}"#;
        let s: Store = serde_json::from_str(old).unwrap();
        assert!(s.alarms[0].link.is_empty() && !s.alarms[0].joined);
    }
}
