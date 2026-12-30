//! "Today" to-do list (Mimi 1.2). Rust owns todo.json, the day rollover and the due timing (the 1 s thread, so it works while the page is throttled).
//! The page keeps the working copy and sends the whole list on every change; the answer is the list as it is stored (after the rollover).
//! File rules (todo_file.rs): temp file + rename, the last good copy .bak, a damaged file kept as .bad, a file from a newer Mimi never rewritten.

use crate::datafile::Saver;
use crate::events::{Emit, send};
use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[path = "todo_file.rs"]
mod file;
#[path = "todo_list.rs"]
pub mod list;
#[path = "todo_parse.rs"]
pub mod parse;
#[path = "todo_time.rs"]
mod time;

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
    /// The watermark from before the first due notice that has not appeared yet: the file keeps it, so a restart says it again.
    unshown: Option<String>,
    /// A change of the owner that lives in memory only (the file is unreadable): the exit looks again.
    unsaved: bool,
    /// Writes the list on its own threads: the caller (the UI thread) never waits for the disk.
    saver: &'static Saver,
    /// The UTC offset (seconds) at the last tick: a change is a daylight-saving or time zone step.
    offset: Option<i32>,
    /// Revision of the list as the page knows it. Joined tasks (from a file that was unreadable at start) raise it; a save based on an older revision gets them back (keep_unseen).
    rev: u64,
    join_rev: u64,
    joined: Vec<Task>,
}

static SAVER: Saver = Saver::new("todo-save", file::write_text);

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    Mutex::new(State {
        doc: Doc::default(),
        mode: file::OK,
        ready: false,
        path: None,
        moved: 0,
        note: "",
        wrote: None,
        unshown: None,
        unsaved: false,
        saver: &SAVER,
        offset: None,
        rev: 1,
        join_rev: 0,
        joined: Vec::new(),
    })
});

fn st() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Serialize, Clone)]
pub struct Out {
    pub doc: Doc,
    pub moved: usize,
    /// "ok", "newer" (a later Mimi wrote the file: nothing is saved), "unreadable" (cannot be read now: nothing is saved yet), "failed" (the write failed; the next change tries again).
    pub state: &'static str,
    /// The revision of this list. The page sends it back with its next save.
    pub rev: u64,
    /// Tasks that joined the list from a file that could not be read at start (the page adds the ones it does not have).
    pub merged: usize,
    /// On load: "" , "restored" (from the last good copy), "damaged" (kept as todo.json.bad), "repaired" (a copy of the original is todo.json.bad).
    pub note: &'static str,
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

/// Hands the list to the writer when the file may be written. A write that fails is told as "todo-save" and tried again
/// (datafile::Saver). Returns the state name and the tasks that joined from a file that was unreadable until now. join: only a save from the page may join them (it can show them).
fn persist(s: &mut State, join: bool) -> (&'static str, usize) {
    let Some(path) = s.path.clone() else { return ("failed", 0) };
    let mut joined = 0;
    if s.mode == file::UNREADABLE && join {
        let before = s.doc.tasks.len();
        s.mode = file::settle(&path, &mut s.doc, today()); // the file can be read now: join it, or stay unreadable
        joined = s.doc.tasks.len().saturating_sub(before);
    }
    if s.mode != file::OK {
        return (name(s.mode), 0);
    }
    s.wrote = Some(Instant::now());
    let mut kept = s.doc.clone();
    if let Some(due) = &s.unshown {
        kept.due.clone_from(due);
    }
    let Ok(text) = serde_json::to_string(&kept) else { return ("failed", joined) };
    s.saver.put(&path, text); // under the state lock: the newest list is written last
    s.unsaved = false;
    let saver = s.saver;
    std::thread::spawn(move || saver.flush());
    (if saver.failing() { "failed" } else { "ok" }, joined)
}

/// The last tries at exit: until the file takes the list or `limit` has passed. It runs on its own thread, so a hung disk cannot hold the exit.
fn flush(state: &'static Mutex<State>, limit: Duration) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    let end = Instant::now() + limit;
    std::thread::spawn(move || {
        loop {
            let (memory_only, saver) = {
                let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
                if s.unsaved {
                    persist(&mut s, true);
                }
                (s.unsaved && s.mode == file::UNREADABLE, s.saver) // a newer file is never written: nothing to wait for
            };
            let done = saver.flush_within(Duration::ZERO) && !memory_only; // the write itself has no state lock
            if done || Instant::now() >= end {
                return tx.send(done);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    rx.recv_timeout(limit).unwrap_or(false)
}

/// Exit: a list that was not saved gets a last, time-limited save. True: nothing is left to save.
pub fn today_flush(limit: Duration) -> bool {
    flush(&STATE, limit)
}

pub fn spawn(dir: &Path, emit: &Emit) {
    crate::datafile::host(emit);
    {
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
    let emit = emit.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            tick(&emit);
        }
    });
}

fn tick(emit: &Emit) {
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
    let due = due_tick(&mut s, now, blocked, shifted);
    // The watermark is kept in the file when something was announced, and once a minute while timed tasks wait (a restart then knows what it missed).
    let timed = s.doc.tasks.iter().any(|t| t.done.is_none() && t.time.is_some());
    if due.is_some() || (timed && s.wrote.is_none_or(|w| w.elapsed() > Duration::from_secs(60))) {
        persist(&mut s, false);
    }
    drop(s);
    if let Some(o) = day {
        send(emit, "today-day", &o);
    }
    if let Some(d) = due {
        let (kind, id, count) = match d {
            Due::One(id) => ("one", Some(id), 1),
            Due::Several(n) => ("several", None, n),
            Due::Many(n) => ("many", None, n),
        };
        let mut payload = serde_json::json!({ "kind": kind, "id": id, "count": count });
        payload.sort_all_objects(); // the app's serde_json sorts the keys of a json! value
        send(emit, "today-due", &payload);
    }
}

/// due_step_in for the running app: what it returns counts as told only after `today_due_shown`.
fn due_tick(s: &mut State, now: NaiveDateTime, blocked: bool, shifted: bool) -> Option<Due> {
    let before = s.doc.due.clone();
    let due = due_step_in(&mut s.doc, now, blocked, shifted);
    if due.is_some() {
        s.unshown.get_or_insert(before);
    }
    due
}

/// Every due notice has appeared on the screen: the watermark may be kept.
pub fn today_due_shown() {
    let mut s = st();
    if s.unshown.take().is_some() {
        persist(&mut s, false);
    }
}

/// The page starts: it gets the list (rolled over to today) and from now on hears "today-due" and "today-day".
/// "moved" and "note" stay until "today_seen": Home reads the list before the panel shows them.
pub fn today_load() -> Out {
    let mut s = st();
    s.ready = true;
    Out { doc: s.doc.clone(), moved: s.moved, merged: 0, rev: s.rev, state: name(s.mode), note: s.note }
}

/// The owner has seen the start message.
pub fn today_seen() {
    let mut s = st();
    (s.moved, s.note) = (0, "");
}

/// The page changed the list: check it, roll it over, keep it, write it. The watermark stays Rust's own.
pub fn today_save(doc: Doc) -> Out {
    save_on(&mut st(), doc)
}

fn save_on(s: &mut State, doc: Doc) -> Out {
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
    let (state, merged) = persist(s, true);
    s.unsaved = state == "unreadable";
    if merged > 0 {
        s.rev += 1;
        s.join_rev = s.rev;
        s.joined = s.doc.tasks[s.doc.tasks.len().saturating_sub(merged)..].to_vec();
    }
    s.doc.rev = s.rev;
    Out { doc: s.doc.clone(), moved, merged, rev: s.rev, state, note: "" }
}

#[cfg(test)]
#[path = "todo_tests.rs"]
mod tests;

#[cfg(test)]
mod emit_tests {
    use super::*;

    /// One tick on a list in memory (no path, so nothing is written).
    #[test]
    fn emits_today_day_and_today_due() {
        let now = Local::now().naive_local();
        let today = now.date().format(DATE_FMT).to_string();
        {
            let mut s = st();
            s.ready = true;
            s.doc.day = "2000-01-01".into();
            s.doc.due = (now - chrono::Duration::seconds(90)).format(STAMP_FMT).to_string();
            s.doc.tasks = vec![Task { id: "a".into(), text: "Tea".into(), date: today.clone(), time: Some(now.format("%H:%M").to_string()), ..Default::default() }];
        }
        let (emit, seen) = crate::events::recorder();
        tick(&emit);
        let day = format!(
            r#"today-day {{"doc":{{"v":0,"seq":0,"day":"{today}","one":null,"bind":null,"tasks":[{{"id":"a","text":"Tea","date":"{today}","time":"{}","ord":0,"carried":false,"done":null}}],"due":"{}","rev":0}},"moved":0,"state":"ok","rev":1,"merged":0,"note":""}}"#,
            now.format("%H:%M"),
            (now - chrono::Duration::seconds(90)).format(STAMP_FMT)
        );
        assert_eq!(seen(), [day, r#"today-due {"count":1,"id":"a","kind":"one"}"#.to_string()]);
    }
}
