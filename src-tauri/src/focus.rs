//! Focus timer with stars and streaks. The timer runs here (page timers throttle); focus.json keeps the end time and
//! the finished sessions per day (about 3 years, so a streak can pass 60), so a restart does not lose a running session.

use chrono::{Duration as Days, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

use crate::grow;

mod file;
pub use file::flush;
use file::{load_file, reset_days, retry, save};

#[derive(Clone, Serialize, Deserialize, Default)]
struct Day {
    date: String,
    done: u32,
}

#[derive(Clone, Serialize, Deserialize, Default)]
struct Data {
    end_at: Option<i64>,
    len_min: u32,
    days: Vec<Day>,
    best: u32,
    /// focus.json could not be loaded and is still in place: settle() runs before any write.
    #[serde(skip)]
    held: bool,
    /// "Reset streak" while held: the file's days must not come back.
    #[serde(skip)]
    reset: bool,
    /// The timer was started or stopped while held: the file's timer is stale then.
    #[serde(skip)]
    timed: bool,
    /// The last write failed: the thread tries again.
    #[serde(skip)]
    unsaved: bool,
}

static DATA: Mutex<Data> = Mutex::new(Data { end_at: None, len_min: 25, days: Vec::new(), best: 0, held: false, reset: false, timed: false, unsaved: false });
static PATH: OnceLock<PathBuf> = OnceLock::new();
/// A session ended while Mimi was closed: the page says "Time for a break" once.
static UNSEEN: AtomicBool = AtomicBool::new(false);
/// A session that ended while Mimi was off counts only when it ended less than this long ago.
const GRACE_MS: i64 = 5 * 60_000;

#[derive(Clone, Serialize)]
pub struct Status {
    end_at: Option<i64>,
    len_min: u32,
    stars_today: u32,
    streak: u32,
    best: u32,
    crown: bool,
    unseen: bool,
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn lock() -> std::sync::MutexGuard<'static, Data> {
    DATA.lock().unwrap_or_else(|e| e.into_inner())
}

/// How many days are kept. A streak can never be longer than this (about 3 years). Older files hold 60 days and still load.
const KEEP_DAYS: usize = 1100;

/// Days in a row with at least one finished session, ending today (or yesterday while today is still empty).
fn streak(days: &[Day], today: &str) -> u32 {
    let Ok(mut d) = NaiveDate::parse_from_str(today, "%Y-%m-%d") else { return 0 };
    let done: HashSet<&str> = days.iter().filter(|x| x.done > 0).map(|x| x.date.as_str()).collect();
    let has = |d: NaiveDate| done.contains(d.format("%Y-%m-%d").to_string().as_str());
    if !has(d) {
        d -= Days::days(1);
    }
    let mut n = 0;
    while has(d) {
        n += 1;
        d -= Days::days(1);
    }
    n
}

/// Counts one finished session on `today`; keeps the last KEEP_DAYS days.
fn add_done(data: &mut Data, today: &str) {
    match data.days.iter_mut().find(|d| d.date == today) {
        Some(d) => d.done += 1,
        None => data.days.push(Day { date: today.to_string(), done: 1 }),
    }
    data.days.sort_by(|a, b| a.date.cmp(&b.date));
    let extra = data.days.len().saturating_sub(KEEP_DAYS);
    data.days.drain(..extra);
    data.best = data.best.max(streak(&data.days, today));
}

fn status(d: &Data, unseen: bool) -> Status {
    let t = today();
    // Test hook: MIMI_TEST_STREAK=7 shows a 7-day streak (the crown).
    let fake = hook!("MIMI_TEST_STREAK").and_then(|v| v.parse::<u32>().ok());
    let streak = fake.unwrap_or_else(|| streak(&d.days, &t));
    Status {
        end_at: d.end_at,
        len_min: d.len_min,
        stars_today: d.days.iter().find(|x| x.date == t).map_or(0, |x| x.done),
        streak,
        best: d.best.max(streak),
        crown: streak >= 7,
        unseen,
    }
}

/// One session is over: count it, save it, tell the page.
fn finish(app: &AppHandle, d: &mut Data) {
    d.end_at = None;
    add_done(d, &today());
    save(d);
    grow::bump(app); // the focus lock is held: focus first, grow second
    let _ = app.emit("focus-done", status(d, false));
}

pub fn spawn(app: &AppHandle) {
    if let Ok(dir) = app.path().app_config_dir() {
        let path = dir.join("focus.json");
        // No file is an empty history; a file that cannot be read or parsed is NOT (the Kiln import must not count it as done).
        let readable = load_file(&path, &mut lock());
        let _ = PATH.set(path);
        // The old history becomes the Kiln counter once. It runs BEFORE the late session below is counted, which calls grow::bump itself.
        let history = readable.then(|| { let d = lock(); (d.days.iter().fold(0u32, |n, x| n.saturating_add(x.done)), d.best) });
        grow::init(&dir, history);
    }
    {
        let mut d = lock();
        if let Some(end) = d.end_at.filter(|e| *e <= now_ms()) {
            d.end_at = None;
            if now_ms() - end <= GRACE_MS {
                add_done(&mut d, &today());
                save(&mut d); // the star is on disk before the Kiln counts it
                grow::bump(app);
                UNSEEN.store(true, Ordering::SeqCst);
            }
            save(&mut d);
        }
    }
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            let read = retry(); // a held or unsaved history: as soon as the file is free
            let wait = {
                let mut d = lock();
                match d.end_at {
                    Some(end) if end <= now_ms() => {
                        if now_ms() - end <= GRACE_MS {
                            finish(&app, &mut d);
                        } else {
                            d.end_at = None; // the PC slept through it: no late star
                            save(&mut d);
                        }
                        1000
                    }
                    Some(end) => (end - now_ms()).clamp(200, 5000) as u64,
                    None => 5000,
                }
            };
            if read {
                let now = status(&lock(), false); // after a session that ended just now: the page must hear "done" first
                let _ = app.emit("focus-state", now);
            }
            std::thread::sleep(Duration::from_millis(wait));
        }
    });
}

#[tauri::command]
pub fn focus_status() -> Status {
    status(&lock(), UNSEEN.swap(false, Ordering::SeqCst))
}

/// Starts a session of 1 to 120 minutes (a running session is not restarted).
#[tauri::command]
pub fn focus_start(minutes: u32) -> Result<Status, String> {
    if !(1..=120).contains(&minutes) {
        return Err("Focus time must be 1 to 120 minutes.".into());
    }
    let mut d = lock();
    if d.end_at.is_none() {
        d.end_at = Some(now_ms() + i64::from(minutes) * 60_000);
        d.len_min = minutes;
        d.timed = d.held;
        save(&mut d);
    }
    Ok(status(&d, false))
}

#[tauri::command]
pub fn focus_stop() -> Status {
    let mut d = lock();
    if d.end_at.take().is_some() {
        d.timed = d.held;
        save(&mut d);
    }
    status(&d, false)
}

/// Settings "Reset streak": forget every finished day.
#[tauri::command]
pub fn focus_reset() -> Status {
    let mut d = lock();
    reset_days(PATH.get().map(PathBuf::as_path), &mut d);
    save(&mut d);
    status(&d, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(list: &[(&str, u32)]) -> Vec<Day> {
        list.iter().map(|(d, n)| Day { date: d.to_string(), done: *n }).collect()
    }

    #[test]
    fn streak_counts_days_in_a_row() {
        let d = days(&[("2026-12-14", 1), ("2026-12-15", 2), ("2026-12-16", 1)]);
        assert_eq!(streak(&d, "2026-12-16"), 3);
    }

    #[test]
    fn an_empty_today_does_not_break_the_streak_yet() {
        let d = days(&[("2026-12-14", 1), ("2026-12-15", 1)]);
        assert_eq!(streak(&d, "2026-12-16"), 2);
        assert_eq!(streak(&d, "2026-12-17"), 0, "a whole day missed");
    }

    #[test]
    fn a_gap_ends_the_streak() {
        let d = days(&[("2026-12-12", 1), ("2026-12-14", 1), ("2026-12-15", 1), ("2026-12-16", 1)]);
        assert_eq!(streak(&d, "2026-12-16"), 3);
    }

    #[test]
    fn streak_crosses_month_and_year_and_leap_day() {
        let d = days(&[("2026-12-30", 1), ("2026-12-31", 1), ("2027-01-01", 1)]);
        assert_eq!(streak(&d, "2027-01-01"), 3);
        let l = days(&[("2028-02-28", 1), ("2028-02-29", 1), ("2028-03-01", 1)]);
        assert_eq!(streak(&l, "2028-03-01"), 3);
        assert_eq!(streak(&days(&[("2026-12-16", 0)]), "2026-12-16"), 0, "a zero day is no day");
        assert_eq!(streak(&[], "bad date"), 0);
    }

    fn day(start: NaiveDate, i: i64) -> String {
        (start + Days::days(i)).format("%Y-%m-%d").to_string()
    }

    #[test]
    fn add_done_counts_sorts_and_keeps_the_last_days() {
        let mut d = Data::default();
        add_done(&mut d, "2026-12-16");
        add_done(&mut d, "2026-12-16");
        assert_eq!(d.days[0].done, 2);
        assert_eq!(d.best, 1);
        let start = NaiveDate::from_ymd_opt(2022, 1, 1).unwrap();
        for i in 0..(KEEP_DAYS as i64 + 40) {
            add_done(&mut d, &day(start, i));
        }
        assert_eq!(d.days.len(), KEEP_DAYS);
        assert!(d.days.windows(2).all(|w| w[0].date < w[1].date));
    }

    #[test]
    fn a_streak_can_pass_60_days() {
        let mut d = Data::default();
        let start = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        for i in 0..100 {
            add_done(&mut d, &day(start, i));
        }
        let last = day(start, 99);
        assert_eq!(d.days.len(), 100, "nothing is trimmed at 100 days");
        assert_eq!(streak(&d.days, &last), 100);
        assert_eq!(d.best, 100, "the best streak follows the real streak (it was stuck at 60)");
    }

    #[test]
    fn an_old_focus_file_with_60_days_still_loads() {
        let old = r#"{"end_at":null,"len_min":25,"days":[{"date":"2026-12-15","done":2},{"date":"2026-12-16","done":1}],"best":3}"#;
        let d: Data = serde_json::from_str(old).unwrap();
        assert_eq!((d.days.len(), d.best), (2, 3));
        assert_eq!(streak(&d.days, "2026-12-16"), 2);
    }

    #[test]
    fn resetting_the_streak_does_not_touch_the_kiln_counter() {
        grow::test_set_sessions(12);
        let _ = focus_reset();
        assert_eq!(grow::test_sessions(), 12);
    }
}
