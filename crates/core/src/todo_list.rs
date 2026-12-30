//! The list rules (mimi-1.2: today-store.ts, today-util.ts). The panel keeps a working copy, changes it here and hands the
//! whole list to "today_save". Every change takes a snapshot first, so Undo is exact.

use super::parse::{Parsed, hhmm};
use super::{Doc, MAX_TITLE, Task, pdate, ptime};
use chrono::{Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Timelike};

pub const MAX_OPEN: usize = 100;
/// Finished tasks kept for the day.
pub const MAX_DONE: usize = 100;
pub const UNDO_MAX: usize = 40;
/// Minutes a task counts as "due now" after its time.
const DUE_WINDOW: i64 = 20;
const SNOOZE_MIN: i64 = 10;

fn ymd(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

fn now_min(now: NaiveDateTime) -> i64 {
    i64::from(now.hour() * 60 + now.minute())
}

/// The task time as minutes of the day.
pub fn minutes(t: &Task) -> Option<i64> {
    let at = ptime(t.time.as_deref()?)?;
    Some(i64::from(at.hour() * 60 + at.minute()))
}

pub fn find<'a>(d: &'a Doc, id: &str) -> Option<&'a Task> {
    d.tasks.iter().find(|t| t.id == id)
}

fn open_mut<'a>(d: &'a mut Doc, id: &str) -> Option<&'a mut Task> {
    d.tasks.iter_mut().find(|t| t.id == id && t.done.is_none())
}

pub fn open_count(d: &Doc) -> usize {
    d.tasks.iter().filter(|t| t.done.is_none()).count()
}

/// The time has come, up to DUE_WINDOW minutes ago. After that the task is a normal task again: no "overdue" state.
pub fn is_due(t: &Task, now: NaiveDateTime) -> bool {
    t.done.is_none() && t.date == ymd(now.date()) && minutes(t).is_some_and(|m| (0..=DUE_WINDOW).contains(&(now_min(now) - m)))
}

/// Today's open tasks: due now, then timed ones by time, then the rest by order.
pub fn queue(d: &Doc, now: NaiveDateTime) -> Vec<&Task> {
    let today = ymd(now.date());
    let rank = |t: &Task| {
        if is_due(t, now) {
            0
        } else if t.time.is_some() {
            1
        } else {
            2
        }
    };
    let mut q: Vec<&Task> = d.tasks.iter().filter(|t| t.done.is_none() && t.date <= today).collect();
    q.sort_by_key(|t| (rank(t), minutes(t).unwrap_or(0), t.ord));
    q
}

/// Open tasks of later days: by day, time, order.
pub fn later_list(d: &Doc, now: NaiveDateTime) -> Vec<&Task> {
    let today = ymd(now.date());
    let mut q: Vec<&Task> = d.tasks.iter().filter(|t| t.done.is_none() && t.date > today).collect();
    q.sort_by_key(|t| (t.date.clone(), minutes(t).unwrap_or(i64::MAX), t.ord));
    q
}

/// Finished tasks, the latest first.
pub fn done_list(d: &Doc) -> Vec<&Task> {
    let mut q: Vec<&Task> = d.tasks.iter().filter(|t| t.done.is_some()).collect();
    q.sort_by(|a, b| b.done.cmp(&a.done));
    q
}

/// The one thing: a task with a focus session, then a due task, then the pinned task, then the first of the day.
pub fn hero(d: &Doc, now: NaiveDateTime) -> Option<&Task> {
    let q = queue(d, now);
    let bound = d.bind.as_ref().and_then(|b| find(d, &b.id)).filter(|t| t.done.is_none());
    bound.or_else(|| q.iter().copied().find(|t| is_due(t, now))).or_else(|| q.iter().copied().find(|t| d.one.as_deref() == Some(t.id.as_str()))).or_else(|| q.first().copied())
}

/// None: the list is full.
pub fn add(d: &mut Doc, p: &Parsed) -> Option<String> {
    if open_count(d) >= MAX_OPEN {
        return None;
    }
    // A repaired file may hold "t<n>" ids above seq.
    loop {
        d.seq += 1;
        let id = format!("t{}", d.seq);
        if find(d, &id).is_none() {
            let text = p.text.chars().take(MAX_TITLE).collect();
            d.tasks.push(Task { id: id.clone(), text, date: ymd(p.date), time: p.time.map(hhmm), ord: d.seq, carried: false, done: None });
            return Some(id);
        }
    }
}

fn release(d: &mut Doc, id: &str) {
    if d.one.as_deref() == Some(id) {
        d.one = None;
    }
    if d.bind.as_ref().is_some_and(|b| b.id == id) {
        d.bind = None;
    }
}

pub fn finish(d: &mut Doc, id: &str, now: NaiveDateTime) -> bool {
    let Some(t) = open_mut(d, id) else { return false };
    t.done = Some(now.format("%Y-%m-%dT%H:%M:%S").to_string());
    release(d, id);
    // the oldest finished tasks go
    let old: Vec<String> = done_list(d).iter().skip(MAX_DONE).map(|t| t.id.clone()).collect();
    d.tasks.retain(|t| !old.contains(&t.id));
    true
}

pub fn unfinish(d: &mut Doc, id: &str, now: NaiveDateTime) -> bool {
    let Some(t) = d.tasks.iter_mut().find(|t| t.id == id && t.done.is_some()) else { return false };
    t.done = None;
    // finished after midnight for an earlier day: it comes back into today
    if t.date < ymd(now.date()) {
        t.date = ymd(now.date());
        t.carried = true;
    }
    true
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Later {
    End,
    Tomorrow,
}

/// To the end of today, its time cleared. The only open task of today goes to tomorrow.
pub fn later(d: &mut Doc, id: &str, now: NaiveDateTime) -> Option<Later> {
    let only = queue(d, now).len() <= 1;
    let next = d.seq + 1;
    let t = open_mut(d, id)?;
    t.time = None;
    let went = if only {
        t.date = ymd(now.date() + Duration::days(1));
        t.carried = false;
        Later::Tomorrow
    } else {
        t.ord = next;
        d.seq = next;
        Later::End
    };
    release(d, id);
    Some(went)
}

pub fn to_tomorrow(d: &mut Doc, id: &str, now: NaiveDateTime) -> bool {
    let Some(t) = open_mut(d, id) else { return false };
    (t.date, t.time, t.carried) = (ymd(now.date() + Duration::days(1)), None, false);
    release(d, id);
    true
}

/// "10 min later": the time moves on from now. Returns the new time.
pub fn snooze(d: &mut Doc, id: &str, now: NaiveDateTime) -> Option<String> {
    let t = open_mut(d, id).filter(|t| t.time.is_some())?;
    let at = after(now, SNOOZE_MIN * 60);
    let time = hhmm(at.hour() * 60 + at.minute());
    (t.time, t.date) = (Some(time.clone()), ymd(at.date()));
    Some(time)
}

/// The wall clock `secs` of real time after `now`: a daylight-saving step on the way adds or takes its hour.
pub(crate) fn after(now: NaiveDateTime, secs: i64) -> NaiveDateTime {
    after_with(now, secs, utc_of, |utc| Local.from_utc_datetime(&utc).naive_local())
}

/// Real seconds from the wall clock `now` to the wall clock `then`.
pub fn seconds_until(now: NaiveDateTime, then: NaiveDateTime) -> i64 {
    seconds_with(now, then, utc_of)
}

// ponytail: in the hour that comes twice the first one is taken; the wall clock alone cannot tell them apart.
fn utc_of(wall: NaiveDateTime) -> Option<NaiveDateTime> {
    Local.from_local_datetime(&wall).earliest().map(|t| t.naive_utc())
}

/// A wall time that does not exist (the skipped hour) falls back to plain clock arithmetic.
fn after_with(now: NaiveDateTime, secs: i64, utc: impl Fn(NaiveDateTime) -> Option<NaiveDateTime>, wall: impl Fn(NaiveDateTime) -> NaiveDateTime) -> NaiveDateTime {
    let plain = now + Duration::seconds(secs);
    // In the repeated hour the result can fall back to before `now`: a task must stay ahead, so plain arithmetic then.
    utc(now).map(|at| wall(at + Duration::seconds(secs))).filter(|then| secs <= 0 || *then > now).unwrap_or(plain)
}

fn seconds_with(now: NaiveDateTime, then: NaiveDateTime, utc: impl Fn(NaiveDateTime) -> Option<NaiveDateTime>) -> i64 {
    utc(now).zip(utc(then)).map_or((then - now).num_seconds(), |(a, b)| (b - a).num_seconds())
}

pub fn pin(d: &mut Doc, id: &str, now: NaiveDateTime) -> bool {
    let today = ymd(now.date());
    if d.one.as_deref() == Some(id) || !d.tasks.iter().any(|t| t.id == id && t.done.is_none() && t.date <= today) {
        return false;
    }
    d.one = Some(id.to_owned());
    true
}

pub fn remove(d: &mut Doc, id: &str) -> bool {
    let n = d.tasks.len();
    d.tasks.retain(|t| t.id != id);
    release(d, id);
    d.tasks.len() != n
}

/// The words may carry a new time or day. A passed time with no day named rolls to tomorrow, as Add does.
pub fn edit(d: &mut Doc, id: &str, p: &Parsed) -> bool {
    if p.text.is_empty() && !p.has_time && !p.has_day {
        return false;
    }
    let Some(t) = d.tasks.iter_mut().find(|t| t.id == id) else { return false };
    let before = t.clone();
    if !p.text.is_empty() {
        t.text = p.text.chars().take(MAX_TITLE).collect();
    }
    if p.has_time {
        t.time = p.time.map(hhmm);
    }
    if p.has_day || p.rolled {
        (t.date, t.carried) = (ymd(p.date), false);
    }
    // nothing changed: no Undo step and no save
    *t != before
}

/// Whole days from today to the date of a task.
pub fn days_ahead(date: &str, now: NaiveDateTime) -> i64 {
    pdate(date).map_or(0, |d| (d - now.date()).num_days())
}

pub struct Snap {
    tasks: Vec<Task>,
    one: Option<String>,
    day: String,
}

pub fn snapshot(d: &Doc) -> Snap {
    Snap { tasks: d.tasks.clone(), one: d.one.clone(), day: d.day.clone() }
}

pub fn push(stack: &mut Vec<Snap>, s: Snap) {
    stack.push(s);
    if stack.len() > UNDO_MAX {
        stack.remove(0);
    }
}

/// Puts the last snapshot back. The focus link stays, unless its task is no longer open. The day of the snapshot comes
/// back too, so an Undo after midnight is rolled over again by the save.
pub fn pop(stack: &mut Vec<Snap>, d: &mut Doc) -> bool {
    let Some(s) = stack.pop() else { return false };
    (d.tasks, d.one, d.day) = (s.tasks, s.one, s.day);
    if d.bind.as_ref().is_some_and(|b| !d.tasks.iter().any(|t| t.id == b.id && t.done.is_none())) {
        d.bind = None;
    }
    true
}

#[cfg(test)]
#[path = "todo_list_tests.rs"]
mod tests;
