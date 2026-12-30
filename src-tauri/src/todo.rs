//! "Today" to-do list (Mimi 1.2). Rust owns todo.json, the day rollover and the due timing (the 1 s thread, so it works while the page is throttled).
//! The page keeps the working copy and sends the whole list on every change; the answer is the list as it is stored (after the rollover).
//! File rules (todo_file.rs): temp file + rename, the last good copy .bak, a damaged file kept as .bad, a file from a newer Mimi never rewritten.

use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{LazyLock, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[path = "todo_file.rs"]
mod file;

pub const VERSION: u32 = 1;
/// The longest title (characters). The page cuts the input at the same length.
pub const MAX_TITLE: usize = 140;
/// A hard backstop. The page stops at 100 open and keeps 100 done tasks, so a normal list never reaches it.
const MAX_TASKS: usize = 500;
/// A due notice for one task needs a tick that is this fresh; after a longer gap (sleep, Mimi closed) the page gets one summary.
const FRESH_MS: i64 = 120_000;
/// A watermark this far ahead of the clock means the clock was set back for real. A daylight-saving or time zone step is told apart by the changed UTC offset (tick): that one is waited out.
const BACK_MS: i64 = 5 * 60_000;
const DATE_FMT: &str = "%Y-%m-%d";
const STAMP_FMT: &str = "%Y-%m-%dT%H:%M:%S";

#[derive(Clone, Serialize, Deserialize, Default, Debug, PartialEq)]
pub struct Task {
    pub id: String,
    pub text: String,
    /// Local date, "2026-12-25".
    pub date: String,
    /// "HH:MM" or none.
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub ord: u64,
    /// Moved over from an earlier day (the "From yesterday" mark).
    #[serde(default)]
    pub carried: bool,
    /// Local time it was finished, "2026-12-25T15:04:05", or none.
    #[serde(default)]
    pub done: Option<String>,
}

/// The task a focus session was started for: "run" while it counts down, "ask" once it ended and the question "Is it done?" waits.
#[derive(Clone, Serialize, Deserialize, Default, Debug, PartialEq)]
pub struct Bind {
    pub id: String,
    pub state: String,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct Doc {
    #[serde(default)]
    pub v: u32,
    #[serde(default)]
    pub seq: u64,
    /// The local day this list was last rolled over to.
    #[serde(default)]
    pub day: String,
    /// The task the owner made "the one thing" (today only).
    #[serde(default)]
    pub one: Option<String>,
    #[serde(default)]
    pub bind: Option<Bind>,
    #[serde(default)]
    pub tasks: Vec<Task>,
    /// Watermark of the due notices: every task time up to here is announced or was already past when it was saved. Owned by Rust (a page save never sets it).
    #[serde(default)]
    pub due: String,
    /// The revision of the list the page based this save on (set by Rust in every answer). A save based on an older revision never removes tasks that joined later (keep_unseen).
    #[serde(default)]
    pub rev: u64,
}

/// Tasks that joined from a file after the page's copy was made are put back into a save that was based on an older revision: the page has not seen them, so it cannot have deleted them.
pub(crate) fn keep_unseen(d: &mut Doc, join_rev: u64, joined: &[Task]) {
    if d.rev >= join_rev {
        return;
    }
    for t in joined {
        match d.tasks.iter().find(|x| x.id == t.id) {
            None => d.tasks.push(t.clone()),
            // the same id for a different task (the page made its own): the joined task gets a new id, it is not dropped
            Some(x) if x.text != t.text || x.date != t.date => {
                let mut n = t.clone();
                n.id = (1..).map(|k| format!("{}-j{k}", t.id)).find(|c| !d.tasks.iter().any(|y| &y.id == c)).unwrap_or_default();
                d.tasks.push(n);
            }
            Some(_) => {}
        }
    }
}

pub(crate) fn pdate(s: &str) -> Option<NaiveDate> {
    (s.len() == 10).then(|| NaiveDate::parse_from_str(s, DATE_FMT).ok()).flatten()
}
pub(crate) fn ptime(s: &str) -> Option<NaiveTime> {
    (s.len() == 5).then(|| NaiveTime::parse_from_str(s, "%H:%M").ok()).flatten()
}
fn pstamp(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, STAMP_FMT).ok()
}
fn valid_done(s: &str) -> bool {
    s.len() <= 32 && s.get(..10).and_then(pdate).is_some() && s.as_bytes().get(10) == Some(&b'T')
}
fn clip(s: &str) -> String {
    s.trim().chars().take(MAX_TITLE).collect::<String>().trim().to_string()
}

/// Makes any list safe: titles cut to MAX_TITLE, ids unique, dates and times valid, the pin and the focus link only on an open task.
/// A task is dropped only when it has no title or the list is past MAX_TASKS. Returns how many tasks were dropped or repaired.
pub(crate) fn sanitize(d: &mut Doc, today: NaiveDate) -> usize {
    let mut changed = 0;
    let mut ids = HashSet::new();
    let mut n = d.seq;
    let tasks = std::mem::take(&mut d.tasks);
    for mut t in tasks {
        let text = clip(&t.text);
        if text.is_empty() || d.tasks.len() >= MAX_TASKS {
            changed += 1;
            continue;
        }
        changed += usize::from(text != t.text);
        t.text = text;
        let good = !t.id.is_empty() && t.id.len() <= 32 && t.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !good || !ids.insert(t.id.clone()) {
            loop {
                n += 1;
                let id = format!("r{n}");
                if ids.insert(id.clone()) {
                    t.id = id;
                    break;
                }
            }
            changed += 1;
        }
        if pdate(&t.date).is_none() {
            t.date = today.format(DATE_FMT).to_string();
            changed += 1;
        }
        if t.time.as_deref().is_some_and(|x| ptime(x).is_none()) {
            t.time = None;
            changed += 1;
        }
        if t.done.as_deref().is_some_and(|x| !valid_done(x)) {
            t.done = None;
            changed += 1;
        }
        d.tasks.push(t);
    }
    d.v = VERSION;
    d.seq = n;
    let open = |id: &str, tasks: &[Task]| tasks.iter().any(|t| t.id == id && t.done.is_none());
    if d.one.as_deref().is_some_and(|id| !open(id, &d.tasks)) {
        d.one = None;
    }
    if d.bind.as_ref().is_some_and(|b| !open(&b.id, &d.tasks) || !matches!(b.state.as_str(), "run" | "ask")) {
        d.bind = None;
    }
    changed
}

/// The day changed: done tasks of earlier days go; open tasks of earlier days move to today once, keep the neutral "carried" mark and lose their time;
/// the pin is cleared. Runs only when today is later than the stored day (a clock set back does nothing), so it is safe to run again and again. Returns the tasks moved.
pub(crate) fn rollover(d: &mut Doc, today: NaiveDate) -> usize {
    if pdate(&d.day).is_some_and(|x| today <= x) {
        return 0;
    }
    d.tasks.retain(|t| t.done.as_deref().is_none_or(|x| x.get(..10).and_then(pdate).is_none_or(|dd| dd >= today)));
    let mut moved = 0;
    let stamp = today.format(DATE_FMT).to_string();
    for t in d.tasks.iter_mut().filter(|t| t.done.is_none()) {
        if pdate(&t.date).is_none_or(|x| x < today) {
            t.date = stamp.clone();
            t.carried = true;
            t.time = None;
            moved += 1;
        }
    }
    d.one = None;
    d.day = stamp;
    moved
}

#[derive(Debug, PartialEq)]
pub(crate) enum Due {
    One(String),
    /// Several tasks came due together while the owner is here.
    Several(usize),
    /// Tasks came due while the PC slept or Mimi was closed.
    Many(usize),
}

/// One step of the due watch (once a second). Returns what to announce, and moves the watermark up to now, unless it must wait (blocked: a ring, a full-screen app, the page not ready).
/// A time that came due is announced once: after the step it is at or below the watermark. "10 min later" moves the task time above the watermark, which arms it again.
/// A tick that is more than FRESH_MS after the last one (sleep, Mimi closed) or several tasks at once give one summary.
#[cfg(test)]
pub(crate) fn due_step(d: &mut Doc, now: NaiveDateTime, blocked: bool) -> Option<Due> {
    due_step_in(d, now, blocked, false)
}
/// shifted: the UTC offset changed at this step (daylight saving, a time zone): the wall clock moved but no time was set back, so the watermark waits.
pub(crate) fn due_step_in(d: &mut Doc, now: NaiveDateTime, blocked: bool, shifted: bool) -> Option<Due> {
    let Some(wm) = pstamp(&d.due) else {
        d.due = now.format(STAMP_FMT).to_string();
        return None;
    };
    let ahead = (wm - now).num_milliseconds();
    if ahead > BACK_MS && !shifted {
        d.due = now.format(STAMP_FMT).to_string(); // the clock was set back: start again from now
        return None;
    }
    if ahead > 0 || blocked {
        return None;
    }
    d.due = now.format(STAMP_FMT).to_string();
    let today = now.date();
    let at = |t: &Task| -> Option<NaiveDateTime> {
        let (date, time) = (pdate(&t.date)?, ptime(t.time.as_deref()?)?);
        (t.done.is_none() && date == today).then(|| date.and_time(time))
    };
    let hit: Vec<&Task> = d.tasks.iter().filter(|t| at(t).is_some_and(|k| k > wm && k <= now)).collect();
    match hit.as_slice() {
        [] => None,
        [t] if (now - wm).num_milliseconds() <= FRESH_MS && (now - at(t)?).num_milliseconds() <= FRESH_MS => Some(Due::One(t.id.clone())),
        many if (now - wm).num_milliseconds() <= FRESH_MS && many.iter().all(|t| at(t).is_some_and(|k| (now - k).num_milliseconds() <= FRESH_MS)) => Some(Due::Several(many.len())), // two tasks of the same minute, the owner is here
        many => Some(Due::Many(many.len())),
    }
}

// ---- state, commands and the thread ----

struct State {
    doc: Doc,
    mode: u8,
    ready: bool,
    path: Option<PathBuf>,
    /// Tasks moved by a rollover the page has not been told about yet.
    moved: usize,
    note: &'static str,
    wrote: Option<Instant>,
    /// The UTC offset (seconds) at the last tick: a change is a daylight-saving or time zone step.
    offset: Option<i32>,
    /// Revision of the list as the page knows it. Joined tasks (from a file that was unreadable at start) raise it; a save based on an older revision gets them back (keep_unseen).
    rev: u64,
    join_rev: u64,
    joined: Vec<Task>,
    /// A change of the list is not on disk (the write failed, or the file cannot be read): flush() tries once more.
    unsaved: bool,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State { doc: Doc::default(), mode: file::OK, ready: false, path: None, moved: 0, note: "", wrote: None, offset: None, rev: 1, join_rev: 0, joined: Vec::new(), unsaved: false }));

fn st() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Serialize, Clone)]
pub struct Out {
    doc: Doc,
    moved: usize,
    /// "ok", "newer" (a later Mimi wrote the file: nothing is saved), "unreadable" (cannot be read now: nothing is saved yet), "failed" (the write failed; the next change tries again).
    state: &'static str,
    /// The revision of this list. The page sends it back with its next save.
    rev: u64,
    /// Tasks that joined the list from a file that could not be read at start (the page adds the ones it does not have).
    merged: usize,
    /// On load: "" , "restored" (from the last good copy), "damaged" (kept as todo.json.bad), "repaired" (a copy of the original is todo.json.bad).
    note: &'static str,
}

fn name(mode: u8) -> &'static str {
    match mode {
        file::UNREADABLE => "unreadable",
        file::NEWER => "newer",
        _ => "ok",
    }
}

fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// Writes the list when the file may be written. Returns the state name and the tasks that joined from a file that was unreadable until now. join: only a save from the page may join them (it can show them).
fn persist(s: &mut State, join: bool) -> (&'static str, usize) {
    let Some(path) = s.path.clone() else { return ("failed", 0) };
    let mut joined = 0;
    if s.mode == file::UNREADABLE && join {
        let before = s.doc.tasks.len();
        s.mode = file::settle(&path, &mut s.doc, today()); // the file can be read now: join it, or stay unreadable
        joined = s.doc.tasks.len().saturating_sub(before);
    }
    if s.mode != file::OK {
        s.unsaved |= join;
        return (name(s.mode), 0);
    }
    if joined > 0 {
        s.rev += 1;
        s.join_rev = s.rev;
        s.joined = s.doc.tasks[s.doc.tasks.len().saturating_sub(joined)..].to_vec();
    }
    s.wrote = Some(Instant::now());
    s.unsaved = !file::save_to(&path, &s.doc);
    (if s.unsaved { "failed" } else { "ok" }, joined)
}

/// Before the process ends (lib.rs flush_waiting): one more try for a list that is not on disk. Gives up after about 1 s when the list is busy.
pub fn flush() {
    flush_in(&STATE);
}

fn flush_in(state: &Mutex<State>) {
    for _ in 0..20 {
        let mut s = match state.try_lock() {
            Ok(s) => s,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
        };
        if s.unsaved {
            persist(&mut s, true);
        }
        return;
    }
}

pub fn spawn(app: &AppHandle) {
    if let Ok(dir) = app.path().app_config_dir() {
        let path = dir.join("todo.json");
        let l = file::load(&path, today());
        let mut s = st();
        s.doc = l.doc;
        s.mode = l.mode;
        s.note = l.note;
        s.path = Some(path);
        s.moved = rollover(&mut s.doc, today());
        if s.moved > 0 || !l.note.is_empty() {
            persist(&mut s, false);
        }
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        tick(&app);
    });
}

fn tick(app: &AppHandle) {
    let now = Local::now().naive_local();
    let mut s = st();
    let mut day = None;
    let was = s.doc.day.clone();
    let moved = rollover(&mut s.doc, now.date());
    if s.doc.day != was || pdate(&s.doc.day).is_none() {
        if s.ready {
            day = Some(Out { doc: s.doc.clone(), moved, merged: 0, rev: s.rev, state: name(s.mode), note: "" }); // also when no task moved: done tasks of the old day went
        } else {
            s.moved += moved;
        }
        persist(&mut s, false);
    }
    let blocked = !s.ready || crate::alarms::RINGING.load(Ordering::SeqCst) || crate::system::fullscreen_now();
    let off = Local::now().offset().local_minus_utc();
    let shifted = s.offset.is_some_and(|o| o != off);
    s.offset = Some(off);
    let due = due_step_in(&mut s.doc, now, blocked, shifted);
    // The watermark is kept in the file when something was announced, and once a minute while timed tasks wait (a restart then knows what it missed).
    let timed = s.doc.tasks.iter().any(|t| t.done.is_none() && t.time.is_some());
    if due.is_some() || (timed && s.wrote.is_none_or(|w| w.elapsed() > Duration::from_secs(60))) {
        persist(&mut s, false);
    }
    drop(s);
    if let Some(o) = day {
        let _ = app.emit("today-day", o);
    }
    if let Some(d) = due {
        let (kind, id, count) = match d {
            Due::One(id) => ("one", Some(id), 1),
            Due::Several(n) => ("several", None, n),
            Due::Many(n) => ("many", None, n),
        };
        let _ = app.emit("today-due", serde_json::json!({ "kind": kind, "id": id, "count": count }));
    }
}

/// The page starts: it gets the list (rolled over to today) and from now on hears "today-due" and "today-day".
#[tauri::command]
pub fn today_load() -> Out {
    let mut s = st();
    s.ready = true;
    let moved = std::mem::take(&mut s.moved);
    Out { doc: s.doc.clone(), moved, merged: 0, rev: s.rev, state: name(s.mode), note: std::mem::take(&mut s.note) }
}

/// The page changed the list: check it, roll it over, keep it, write it. The watermark stays Rust's own.
#[tauri::command]
pub fn today_save(doc: Doc) -> Out {
    let mut s = st();
    let mut d = doc;
    let t = today();
    sanitize(&mut d, t);
    if s.mode == file::NEWER {
        return Out { doc: d, moved: 0, merged: 0, rev: s.rev, state: "newer", note: "" }; // the page keeps its copy in memory; the file stays as the later Mimi wrote it
    }
    d.due = s.doc.due.clone();
    keep_unseen(&mut d, s.join_rev, &s.joined);
    let moved = rollover(&mut d, t);
    s.doc = d;
    let (state, merged) = persist(&mut s, true);
    s.doc.rev = s.rev;
    Out { doc: s.doc.clone(), moved, merged, rev: s.rev, state, note: "" }
}

#[cfg(test)]
#[path = "todo_tests.rs"]
mod tests;
