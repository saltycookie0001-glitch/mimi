//! Focus timer with stars and streaks. The timer runs here (page timers throttle); focus.json keeps the end time and
//! the finished sessions per day (about 3 years, so a streak can pass 60), so a restart does not lose a running session.

use crate::datafile::{self, Fail, Saver};
use crate::events::{Emit, send};
use chrono::{Duration as Days, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::grow;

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
}

static DATA: Mutex<Data> = Mutex::new(Data { end_at: None, len_min: 25, days: Vec::new(), best: 0 });
static PATH: OnceLock<PathBuf> = OnceLock::new();
/// A session ended while Mimi was closed: the page says "Time for a break" once.
static UNSEEN: AtomicBool = AtomicBool::new(false);
/// focus.json could not be loaded: settle() runs before any write. A damaged file is moved away only then, so a start with no save finds it again.
static KEEP: AtomicBool = AtomicBool::new(false);
/// "Reset streak" while the file was held: its old days must not come back.
static RESET: AtomicBool = AtomicBool::new(false);
/// The timer was started or stopped while the file was held: the file's timer is stale then.
static TIMED: AtomicBool = AtomicBool::new(false);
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

/// The file that was held at start joins the sessions counted since. A timer set since wins over the file's.
fn merge(mem: &mut Data, mut file: Data, reset: bool, timed: bool) {
    if reset {
        file.days.clear();
        file.best = 0;
    }
    for m in mem.days.drain(..) {
        match file.days.iter_mut().find(|d| d.date == m.date) {
            Some(d) => d.done = d.done.saturating_add(m.done),
            None => file.days.push(m),
        }
    }
    file.days.sort_by(|a, b| a.date.cmp(&b.date));
    let extra = file.days.len().saturating_sub(KEEP_DAYS);
    file.days.drain(..extra);
    file.best = file.best.max(mem.best).max(streak(&file.days, &today()));
    if timed {
        (file.end_at, file.len_min) = (mem.end_at, mem.len_min);
    }
    *mem = file;
}

/// Reads again a file that could not be loaded. false: it is still in place, so nothing may be written.
fn settle(d: &mut Data) -> bool {
    let Some(path) = PATH.get().filter(|_| KEEP.load(Ordering::SeqCst)) else { return true };
    match datafile::read::<Data>(path) {
        Ok(Some(file)) => merge(d, file, RESET.load(Ordering::SeqCst), TIMED.load(Ordering::SeqCst)),
        Ok(None) => {}
        Err(Fail::Held(_)) => return false,
        Err(Fail::Damaged(_)) => {
            if !datafile::keep(path) {
                return false;
            }
        }
    }
    KEEP.store(false, Ordering::SeqCst);
    RESET.store(false, Ordering::SeqCst);
    TIMED.store(false, Ordering::SeqCst);
    true
}

static SAVER: Saver = Saver::new("focus-save", datafile::replace);

/// Hands the data to the writer (no file is written here: call write() when the data lock is gone).
/// A held file is never written over; the data waits in memory and the clock looks again.
fn save(d: &mut Data) {
    let Some(path) = PATH.get() else { return };
    if !settle(d) {
        if changed(d) {
            SAVER.hold();
        }
    } else if let Ok(text) = serde_json::to_string(d) {
        SAVER.put(path, text);
    }
}

/// The focus file first: a star is on disk before the Kiln counts it.
fn write() {
    // One at a time: a second caller must not pass the focus file that the first one still writes.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    SAVER.flush();
    grow::write();
}

/// For the focus and Kiln commands: they come from the UI thread, which must not wait for the disk. The text is in
/// the writer already, so the order holds and the exit flush saves it even if this thread has not run.
pub(crate) fn write_soon() {
    std::thread::spawn(write);
}

/// Something in memory that the unread file does not have.
fn changed(d: &Data) -> bool {
    !d.days.is_empty() || RESET.load(Ordering::SeqCst) || TIMED.load(Ordering::SeqCst)
}

/// The focus clock: the old history comes back as soon as the file can be read; a missing or damaged one is written
/// only for a change. The probe has no lock. true: the history is back.
fn reread() -> bool {
    if !KEEP.load(Ordering::SeqCst) {
        return false;
    }
    let found = datafile::read::<Data>(PATH.get().expect("set in spawn"));
    let mut d = lock();
    let free = match found {
        Ok(Some(_)) => true,
        Ok(None) | Err(Fail::Damaged(_)) => changed(&d),
        Err(Fail::Held(_)) => false,
    };
    if free {
        save(&mut d);
    }
    free && !KEEP.load(Ordering::SeqCst)
}

/// Without waiting for the data lock: true while something may not be on disk.
pub(crate) fn waiting() -> bool {
    SAVER.waiting() || KEEP.load(Ordering::SeqCst) && DATA.try_lock().ok().is_none_or(|d| changed(&d))
}

/// At exit: what is not on disk is tried again until it is written or `limit` has passed. false: something of this run
/// is lost. Call it off the UI thread.
pub fn flush_pending(limit: Duration) -> bool {
    datafile::repeat(limit, || {
        let held = {
            let mut d = lock();
            // Without a change, a held or damaged file is left as it is.
            let changed = KEEP.load(Ordering::SeqCst) && changed(&d);
            if changed {
                save(&mut d);
            }
            changed && KEEP.load(Ordering::SeqCst)
        };
        SAVER.flush_within(Duration::ZERO) && !held
    })
}

fn status(d: &Data, unseen: bool) -> Status {
    let t = today();
    // Test hook: MIMI_TEST_STREAK=7 shows a 7-day streak (the crown).
    let fake = hook!("MIMI_TEST_STREAK").and_then(|v| v.parse::<u32>().ok());
    let streak = fake.unwrap_or_else(|| streak(&d.days, &t));
    Status { end_at: d.end_at, len_min: d.len_min, stars_today: d.days.iter().find(|x| x.date == t).map_or(0, |x| x.done), streak, best: d.best.max(streak), crown: streak >= 7, unseen }
}

/// One session is over: count it, save it, tell the page.
fn finish(emit: &Emit, d: &mut Data) {
    d.end_at = None;
    add_done(d, &today());
    save(d);
    grow::bump(emit); // the focus lock is held: focus first, grow second
    send(emit, "focus-done", &status(d, false));
}

/// The PC slept through the end: no late star, and the page drops what it tied to the session.
fn lapse(emit: &Emit, d: &mut Data) {
    d.end_at = None;
    save(d);
    send(emit, "focus-lapsed", &status(d, false));
}

pub fn spawn(dir: &Path, emit: &Emit) {
    datafile::host(emit);
    {
        let path = dir.join("focus.json");
        // No file is an empty history; a file that cannot be read or parsed is NOT (the Kiln import must not count it as done).
        let readable = match datafile::read_at_start::<Data>(&path) {
            Ok(loaded) => {
                if let Some(loaded) = loaded {
                    *lock() = loaded;
                }
                true
            }
            Err(Fail::Held(e)) => {
                eprintln!("mimi: focus.json cannot be read ({e}); nothing is written until it can");
                KEEP.store(true, Ordering::SeqCst);
                false
            }
            Err(Fail::Damaged(e)) => {
                eprintln!("mimi: focus.json is damaged ({e}); kept as focus.json.bak at the next save");
                KEEP.store(true, Ordering::SeqCst);
                false
            }
        };
        let _ = PATH.set(path);
        // The old history becomes the Kiln counter once. It runs BEFORE the late session below is counted, which calls grow::bump itself.
        let history = readable.then(|| {
            let d = lock();
            (d.days.iter().fold(0u32, |n, x| n.saturating_add(x.done)), d.best)
        });
        grow::init(dir, history);
    }
    {
        let mut d = lock();
        if let Some(end) = d.end_at.filter(|e| *e <= now_ms()) {
            d.end_at = None;
            if now_ms() - end <= GRACE_MS {
                add_done(&mut d, &today());
                save(&mut d);
                grow::bump(emit);
                UNSEEN.store(true, Ordering::SeqCst);
            }
            save(&mut d);
        }
    }
    write();
    let emit = emit.clone();
    std::thread::spawn(move || {
        loop {
            let back = reread();
            let wait = {
                let mut d = lock();
                match d.end_at {
                    Some(end) if end <= now_ms() => {
                        if now_ms() - end <= GRACE_MS {
                            finish(&emit, &mut d);
                        } else {
                            lapse(&emit, &mut d);
                        }
                        1000
                    }
                    Some(end) => (end - now_ms()).clamp(200, 5000) as u64,
                    None => 5000,
                }
            };
            write();
            grow::retry(&emit);
            if back {
                let now = status(&lock(), false); // after a session that ended just now: the page hears "done" first
                send(&emit, "focus-state", &now);
            }
            std::thread::sleep(Duration::from_millis(wait));
        }
    });
}
pub fn focus_status() -> Status {
    status(&lock(), UNSEEN.swap(false, Ordering::SeqCst))
}

/// Starts a session of 1 to 120 minutes (a running session is not restarted).
pub fn focus_start(minutes: u32) -> Result<Status, String> {
    if !(1..=120).contains(&minutes) {
        return Err("Focus time must be 1 to 120 minutes.".into());
    }
    let mut d = lock();
    if d.end_at.is_none() {
        d.end_at = Some(now_ms() + i64::from(minutes) * 60_000);
        d.len_min = minutes;
        TIMED.store(KEEP.load(Ordering::SeqCst), Ordering::SeqCst);
        save(&mut d);
    }
    let out = status(&d, false);
    drop(d);
    write_soon();
    Ok(out)
}
pub fn focus_stop() -> Status {
    let mut d = lock();
    if d.end_at.take().is_some() {
        TIMED.store(KEEP.load(Ordering::SeqCst), Ordering::SeqCst);
        save(&mut d);
    }
    let out = status(&d, false);
    drop(d);
    write_soon();
    out
}

/// Settings "Reset streak": forget every finished day.
pub fn focus_reset() -> Status {
    let mut d = lock();
    if !settle(&mut d) {
        RESET.store(true, Ordering::SeqCst);
    }
    d.days.clear();
    d.best = 0;
    save(&mut d);
    let out = status(&d, false);
    drop(d);
    write_soon();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slept_through_session_ends_with_its_own_event() {
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let got = seen.clone();
        let emit: Emit = std::sync::Arc::new(move |name, _| got.lock().unwrap().push(name.to_string()));
        let mut d = Data { end_at: Some(1), len_min: 25, days: Vec::new(), best: 0 };
        lapse(&emit, &mut d);
        assert!(crate::events::flush(Duration::from_secs(2)));
        assert_eq!((d.end_at, d.days.len(), seen.lock().unwrap().as_slice()), (None, 0, ["focus-lapsed".to_string()].as_slice()));
    }

    #[test]
    fn a_timer_touched_while_the_file_was_held_wins() {
        let held = || Data { end_at: Some(5), len_min: 25, days: Vec::new(), best: 0 };
        for (timed, want) in [(true, None), (false, Some(5))] {
            let mut mem = Data { end_at: None, len_min: 25, days: Vec::new(), best: 0 };
            merge(&mut mem, held(), false, timed);
            assert_eq!(mem.end_at, want, "timed {timed}");
        }
    }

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
