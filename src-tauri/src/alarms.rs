//! Alarms: saved to alarms.json, checked every second on a Rust thread (so they ring even
//! while the webview is hidden or throttled). Stages: "soon" (10 min), "near" (2 min), "ring".

use crate::audio::{self, AudioCmd};
use chrono::{Datelike, Local, TimeZone};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub mod cal;
pub mod cmd;
pub mod gsync;

pub use cal::{link_of, remove_events, set_calendar, set_calendar_partial};

const SOON_MS: i64 = 10 * 60_000;
const NEAR_MS: i64 = 2 * 60_000;
/// A meeting with a link gets a "Join" notice this long before it starts.
const JOIN_MS: i64 = 60_000;
/// After a long sleep of the PC, an alarm still rings if it is at most this late.
const LATE_MS: i64 = 60 * 60_000;
/// A ring that nobody stops ends after this long (counted from the start of the ring, not from the alarm time): it is reported as missed.
const RING_CAP_MS: i64 = 10 * 60_000;

/// True while an alarm rings: Mimi then stays visible, even over full-screen apps.
pub static RINGING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug, Default)]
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
    /// The owner wants this alarm in Google Calendar (kept even when a try failed, so the next Save retries).
    #[serde(default)]
    pub gcal: bool,
    /// Id of the Google event made for this alarm (see gsync.rs).
    #[serde(default)]
    pub gcal_id: Option<String>,
    /// When the ring started (Unix ms, set when the stage becomes 3). Old files without it load as None.
    #[serde(default)]
    pub ring_at: Option<i64>,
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
        audio::send(AudioCmd::Restore(None));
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
        a.ring_at = None;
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
                        a.ring_at = None;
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

/// The stage a new alarm starts at: the stage its time left already is, but never "ring" (the tick must still ring it).
/// Without this a 5-minute timer would send its "soon" notice about 1 s after it was set, and the notice would cover whatever the owner was doing.
fn start_stage(left: i64) -> u8 {
    stage_for(left).min(2)
}

/// Snooze: ring again in `minutes` (1 to 30), straight to the "near" stage (no new 10/2-minute warnings).
fn snooze_alarm(a: &mut Alarm, now: i64, minutes: u32) {
    a.planned.get_or_insert(a.at);
    a.at = now + minutes.clamp(1, 30) as i64 * 60_000;
    a.stage = 2;
    a.ring_at = None;
    a.joined = false; // the second ring offers Join again
}

/// True when a ring that began at `ring_at` has gone on for the whole cap.
fn ring_expired(ring_at: Option<i64>, now: i64) -> bool {
    ring_at.is_some_and(|t| now - t >= RING_CAP_MS)
}

/// Stops every ringing alarm (the tray item "Stop alarm"): the same as Stop on each. Returns how many.
fn finish_ringing(s: &mut Store) -> usize {
    let mut n = 0;
    while let Some(i) = s.alarms.iter().position(|a| a.stage == 3) {
        finish(s, i);
        n += 1;
    }
    n
}

/// Tray "Stop alarm".
pub fn stop_all() {
    let mut s = store();
    if finish_ringing(&mut s) > 0 {
        changed(&s);
    }
}

/// One second of the clock on the store: what the page is told, and whether the store changed.
/// Only one alarm rings at a time: after a restart or at the same minute the others wait (stage 2) until the ringing one is stopped, snoozed or ended by the cap.
fn advance(s: &mut Store, now: i64) -> (Vec<(&'static str, Alarm)>, bool) {
    let mut events = vec![];
    let mut dirty = false;
    let mut busy = s.alarms.iter().any(|a| a.stage == 3);
    let mut i = 0;
    while i < s.alarms.len() {
        let a = &mut s.alarms[i];
        if a.off {
            i += 1;
            continue;
        }
        if a.stage == 3 {
            if a.ring_at.is_none_or(|t| t > now) {
                a.ring_at = Some(now); // none yet, or the clock moved back: count the 10 minutes from now
                dirty = true;
            }
            if ring_expired(a.ring_at, now) {
                // Nobody stopped it: end the ring so the siren stops and the volume comes back. The page shows the missed notice.
                events.push(("missed", a.clone()));
                finish(s, i);
                dirty = true;
                busy = s.alarms.iter().any(|x| x.stage == 3);
                continue;
            }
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
                finish(s, i);
                dirty = true;
                continue;
            }
            if stage == 3 && busy {
                i += 1; // another alarm rings: this one waits at its stage and rings after it
                continue;
            }
            a.stage = stage;
            if stage == 3 {
                a.ring_at = Some(now);
                busy = true;
            }
            events.push((["", "soon", "near", "ring"][stage as usize], a.clone()));
            dirty = true;
        }
        i += 1;
    }
    (events, dirty)
}

fn tick(app: &AppHandle) {
    let mut s = store();
    let (events, dirty) = advance(&mut s, now_ms());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_short_alarm_starts_past_its_notice_but_still_rings() {
        // A 5-minute timer: the tick must not send "soon" about 1 s later (the notice would end the Ask chat) ...
        for left in [600_000, 300_000, 120_000, 90_000, 1_000] {
            assert_eq!(start_stage(left), stage_for(left), "left {left}");
        }
        assert_eq!(start_stage(300_000), 1);
        assert_eq!(start_stage(90_000), 2);
        // ... and the ring still comes: the stage at its time (3) is above every start stage, also for a time a little in the past.
        for left in [900_000, 600_000, 300_000, 60_000, 0, -30_000] {
            assert!(stage_for(0) > start_stage(left), "left {left}");
        }
        // A normal alarm keeps its notices: far away it starts at 0, so "soon" (1) and "near" (2) still come.
        assert_eq!(start_stage(3_600_000), 0);
        assert!(stage_for(SOON_MS) > start_stage(3_600_000) && stage_for(NEAR_MS) > start_stage(3_600_000));
    }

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
        let mut a = Alarm { id: "x".into(), label: "x".into(), at: now - 5_000, days: vec![1], source: "manual".into(), stage: 3, joined: true, ..Default::default() };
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

    fn ringing(id: &str, at: i64) -> Alarm {
        Alarm { id: id.into(), label: id.into(), at, source: "manual".into(), stage: 2, ..Default::default() }
    }

    #[test]
    fn a_ring_50_minutes_late_still_gets_the_full_10_minutes() {
        let now = 10_000_000_000;
        let mut s = Store { alarms: vec![ringing("a", now - 50 * 60_000)], dismissed: vec![] };
        let (ev, dirty) = advance(&mut s, now);
        assert!(dirty && ev.iter().any(|(st, _)| *st == "ring"), "50 min late is inside the 1 hour rule");
        assert_eq!(s.alarms[0].ring_at, Some(now), "counted from the start of the ring, not from the alarm time");
        let (ev, _) = advance(&mut s, now + RING_CAP_MS - 1_000);
        assert!(ev.is_empty() && s.alarms[0].stage == 3, "9 min 59 s: still ringing");
        let (ev, dirty) = advance(&mut s, now + RING_CAP_MS);
        assert!(dirty && ev.len() == 1 && ev[0].0 == "missed");
        assert!(s.alarms.is_empty(), "a one-time alarm is gone, so the page stops the siren");
        assert!(ring_expired(Some(0), RING_CAP_MS) && !ring_expired(Some(0), RING_CAP_MS - 1) && !ring_expired(None, i64::MAX));
    }

    #[test]
    fn a_clock_moved_back_keeps_the_cap_at_10_minutes() {
        let now = 10_000_000_000;
        let mut s = Store { alarms: vec![ringing("a", now - 1_000)], dismissed: vec![] };
        advance(&mut s, now); // the ring starts at now
        let back = now - 3_600_000; // the clock jumps back 1 hour
        let (ev, dirty) = advance(&mut s, back);
        assert!(dirty && ev.is_empty());
        assert_eq!(s.alarms[0].ring_at, Some(back), "the start is corrected to the new now");
        advance(&mut s, back + RING_CAP_MS - 1_000);
        assert_eq!(s.alarms[0].stage, 3, "still ringing at 9 min 59 s");
        let (ev, _) = advance(&mut s, back + RING_CAP_MS);
        assert!(ev.len() == 1 && ev[0].0 == "missed", "ends 10 minutes after the corrected start, not 70");
    }

    #[test]
    fn a_repeating_alarm_after_the_cap_goes_to_its_next_day_with_no_ring_start() {
        let now = Local::now().timestamp_millis();
        let mut a = ringing("r", now - 1_000);
        a.days = vec![0, 1, 2, 3, 4, 5, 6];
        let mut s = Store { alarms: vec![a], dismissed: vec![] };
        advance(&mut s, now);
        advance(&mut s, now + RING_CAP_MS);
        assert_eq!((s.alarms[0].stage, s.alarms[0].ring_at), (0, None));
        assert!(s.alarms[0].at > now);
    }

    #[test]
    fn an_old_file_without_ring_at_loads() {
        let old = r#"{"alarms":[{"id":"a","label":"x","at":5,"stage":3}],"dismissed":[]}"#;
        let s: Store = serde_json::from_str(old).unwrap();
        assert_eq!(s.alarms[0].ring_at, None);
        let mut s = s;
        advance(&mut s, 5 + 1_000); // a ringing alarm with no start time starts counting now
        assert_eq!(s.alarms[0].ring_at, Some(1_005));
    }

    #[test]
    fn after_a_restart_alarms_ring_one_at_a_time() {
        let now = 10_000_000_000;
        let mut s = Store { alarms: vec![ringing("a", now - 5 * 60_000), ringing("b", now - 4 * 60_000), ringing("c", now - 3 * 60_000)], dismissed: vec![] };
        let (ev, _) = advance(&mut s, now);
        assert_eq!(ev.iter().filter(|(st, _)| *st == "ring").count(), 1, "one ring at a time");
        assert_eq!(s.alarms.iter().filter(|a| a.stage == 3).count(), 1);
        let first = s.alarms.iter().find(|a| a.stage == 3).unwrap().id.clone();
        let (ev, _) = advance(&mut s, now + 1_000);
        assert!(ev.is_empty(), "the others keep waiting");
        let i = s.alarms.iter().position(|a| a.id == first).unwrap();
        finish(&mut s, i); // Stop
        let (ev, _) = advance(&mut s, now + 2_000);
        assert_eq!(ev.iter().filter(|(st, _)| *st == "ring").count(), 1, "the next one rings after Stop");
        assert_eq!(s.alarms.len(), 2);
    }

    #[test]
    fn a_waiting_alarm_that_becomes_too_late_is_reported_missed_not_rung() {
        let now = 10_000_000_000;
        let mut s = Store { alarms: vec![ringing("a", now - 5 * 60_000), ringing("b", now - 59 * 60_000)], dismissed: vec![] };
        advance(&mut s, now);
        let (ev, _) = advance(&mut s, now + 2 * 60_000); // b is now 61 min late
        assert!(ev.iter().any(|(st, a)| *st == "missed" && a.id == "b"));
    }

    #[test]
    fn stop_alarm_in_the_tray_ends_every_ringing_alarm_and_keeps_the_rest() {
        let now = 10_000_000_000;
        let mut a = ringing("a", now - 1_000);
        a.stage = 3;
        let mut b = ringing("b", now - 2_000);
        b.stage = 3;
        let mut c = ringing("c", now + 3_600_000);
        c.stage = 0;
        let mut s = Store { alarms: vec![a, b, c], dismissed: vec![] };
        assert_eq!(finish_ringing(&mut s), 2);
        assert_eq!(s.alarms.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["c"]);
        assert_eq!(finish_ringing(&mut s), 0);
    }
}
