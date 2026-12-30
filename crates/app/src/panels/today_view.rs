//! What the panel shows, made from the working copy: the one thing, the next two, See all, the preview and the toast.

use super::{Key, STATE, State, Word, now, now_ms};
use crate::backend::Backend;
use crate::panels::Ctx;
use crate::{PanelWindow, TodayData, TodayEntry, TodayRow};
use chrono::{Datelike, NaiveDate, NaiveDateTime, Timelike};
use mimi_core::todo::{Doc, Task, list, parse};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::Cell;
use std::rc::Rc;

thread_local! {
    pub(super) static LANG: Cell<usize> = const { Cell::new(0) };
    static NEXT: Rc<VecModel<TodayRow>> = Rc::default();
    static ENTRIES: Rc<VecModel<TodayEntry>> = Rc::default();
}

pub(super) fn wire_models(ui: &PanelWindow) {
    let data = ui.global::<TodayData>();
    data.set_next(ModelRc::from(NEXT.with(Clone::clone)));
    data.set_entries(ModelRc::from(ENTRIES.with(Clone::clone)));
    // The count and the length are only there to make the number follow the list.
    data.on_below(|lim, _, _| ENTRIES.with(|m| rows_below(m.iter().map(|e| e.header >= 0), lim)));
}

/// Only rows that differ change, so a row keeps its focus and a press that is on.
fn sync<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    while model.row_count() > rows.len() {
        model.remove(model.row_count() - 1);
    }
    for (i, row) in rows.into_iter().enumerate() {
        match model.row_data(i) {
            Some(old) if old == row => {}
            Some(_) => model.set_row_data(i, row),
            None => model.push(row),
        }
    }
}

const WEEKDAYS: [[&str; 7]; 3] = [["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"], ["вс", "пн", "вт", "ср", "чт", "пт", "сб"], ["Baz", "B.e", "Ç.a", "Çər", "C.a", "Cüm", "Şən"]];
/// "today" and "tomorrow" (alarm.today, alarm.tomorrow of 1.2). The panel's own words arrive with each fill; this is
/// for a line that is made outside a fill. A test holds them equal to the words file.
const NEAR: [[&str; 2]; 3] = [["Today", "Tomorrow"], ["Сегодня", "Завтра"], ["Bu gün", "Sabah"]];

/// "Today", "Tomorrow", else "Tue 17".
pub(super) fn day_label(date: NaiveDate, now: NaiveDateTime) -> String {
    let lang = LANG.get();
    match (date - now.date()).num_days() {
        0 => NEAR[lang][0].into(),
        1 => NEAR[lang][1].into(),
        _ => format!("{} {}", WEEKDAYS[lang][date.weekday().num_days_from_sunday() as usize], date.day()),
    }
}

fn word(words: &[SharedString], w: Word) -> &str {
    words.get(w as usize).map_or("", SharedString::as_str)
}

/// "6 h 20 min" (alarm-util.ts duration).
fn duration(words: &[SharedString], mins: i64) -> String {
    let (d, h, m) = (mins / 1440, mins / 60 % 24, mins % 60);
    let part = |w, n: i64| word(words, w).replace("{n}", &n.to_string());
    let parts = if d > 0 {
        vec![part(Word::Days, d), if h > 0 { part(Word::Hours, h) } else { String::new() }]
    } else if mins >= 60 {
        vec![part(Word::Hours, h), if m > 0 { part(Word::Minutes, m) } else { String::new() }]
    } else {
        vec![part(Word::Minutes, m)]
    };
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

/// "in 6 h 20 min" for a task of today that has a time ahead.
fn left(words: &[SharedString], t: &Task, now: NaiveDateTime) -> String {
    let today = now.date().format("%Y-%m-%d").to_string();
    let (Some(at), true) = (list::minutes(t), t.done.is_none() && t.date <= today) else { return String::new() };
    let midnight = now - chrono::Duration::seconds(i64::from(now.num_seconds_from_midnight()));
    let seconds = list::seconds_until(now, midnight + chrono::Duration::minutes(at));
    if list::is_due(t, now) || seconds <= 0 {
        return String::new();
    }
    let mins = (seconds + 59) / 60;
    if mins < 1 { word(words, Word::InLessThanMinute).into() } else { word(words, Word::In).replace("{t}", &duration(words, mins)) }
}

fn row(s: &State, t: &Task, now: NaiveDateTime, words: &[SharedString]) -> TodayRow {
    let ahead = list::days_ahead(&t.date, now);
    let day = chrono::NaiveDate::parse_from_str(&t.date, "%Y-%m-%d").ok().filter(|_| ahead > 0 && t.done.is_none());
    TodayRow {
        id: t.id.as_str().into(),
        title: t.text.as_str().into(),
        time: t.time.as_deref().unwrap_or_default().into(),
        left: left(words, t, now).into(),
        day: day.map_or_else(String::new, |d| day_label(d, now)).into(),
        done: t.done.is_some(),
        carried: t.carried,
        one: s.doc.one.as_deref() == Some(t.id.as_str()),
        focus: s.doc.bind.as_ref().is_some_and(|b| b.state == "run" && b.id == t.id),
        editing: s.edit.as_deref() == Some(t.id.as_str()),
    }
}

/// The task of the big card. A task in edit that a new order pushed out of sight takes its place until the edit ends.
pub(super) fn shown_hero<'a>(doc: &'a Doc, edit: Option<&str>, now: NaiveDateTime) -> Option<&'a Task> {
    let hero = list::hero(doc, now);
    let Some(edited) = edit.and_then(|id| list::find(doc, id)).filter(|t| t.done.is_none()) else { return hero };
    let next = list::queue(doc, now).into_iter().filter(|t| hero.is_none_or(|h| h.id != t.id)).take(2);
    if hero.into_iter().chain(next).any(|t| t.id == edited.id) { hero } else { Some(edited) }
}

/// See all: the task rows that start at or below `lim` in the list (a header is 32 px high, a task 40 px).
pub(super) fn rows_below(headers: impl Iterator<Item = bool>, lim: f32) -> i32 {
    let mut y = 0.0;
    let mut n = 0;
    for header in headers {
        n += i32::from(!header && y >= lim);
        y += if header { 32.0 } else { 40.0 };
    }
    n
}

/// Why the list is empty when it is not the owner's doing: the file is held, or a later Mimi wrote it.
pub(super) fn why_word(status: &str, empty: bool) -> Option<Word> {
    match status {
        "unreadable" if empty => Some(Word::Unreadable),
        "newer" if empty => Some(Word::Newer),
        _ => None,
    }
}

/// 0 nothing, 1 the one thing, 2 due now, 3 focus runs, 4 "Is it done?".
pub(super) fn phase(doc: &Doc, hero: Option<&Task>, running: bool, now: NaiveDateTime) -> i32 {
    let Some(hero) = hero else { return 0 };
    match doc.bind.as_ref().filter(|b| b.id == hero.id).map(|b| b.state.as_str()) {
        Some("run") if running => 3,
        Some("ask") => 4,
        _ if list::is_due(hero, now) => 2,
        _ => 1,
    }
}

/// See all: (colour of the header or -1, task). Today, from yesterday, tomorrow and later, done today.
pub(super) fn sections(doc: &Doc, show_done: bool, now: NaiveDateTime) -> Vec<(i32, usize, Option<&Task>)> {
    let q = list::queue(doc, now);
    let groups = [q.iter().copied().filter(|t| !t.carried).collect::<Vec<_>>(), q.iter().copied().filter(|t| t.carried).collect(), list::later_list(doc, now), list::done_list(doc)];
    let mut out = Vec::new();
    for (i, tasks) in groups.into_iter().enumerate().filter(|(_, g)| !g.is_empty()) {
        out.push((i as i32, tasks.len(), None));
        if i < 3 || show_done {
            out.extend(tasks.into_iter().map(|t| (-1, 0, Some(t))));
        }
    }
    out
}

pub(super) fn fill(ui: &PanelWindow, ctx: &Ctx) {
    LANG.set(Backend::words(ctx.lang).clamp(0, 2) as usize);
    let data = ui.global::<TodayData>();
    let words: Vec<SharedString> = data.get_words().iter().collect();
    let at = now();
    STATE.with_borrow(|s| {
        put_list(&data, s, at, &words);
        put_preview(&data, s, at, &words);
        let toast = s.toast.as_ref();
        data.set_toast(toast.map_or_else(String::new, |t| ["{n}", "{time}", "{d}"].iter().fold(word(&words, t.word).to_owned(), |text, p| text.replace(p, &t.arg))).into());
        let key = |i| {
            toast.and_then(|t| t.keys.get(i)).map_or_else(SharedString::new, |k| match k {
                Key::Undo => word(&words, Word::Undo).into(),
                Key::Tomorrow(_) => word(&words, Word::TomorrowKey).into(),
            })
        };
        data.set_toast_first(key(0));
        data.set_toast_second(key(1));
        data.set_save_failed(s.dirty || s.status == "newer" || s.status == "unreadable");
        data.set_why(why_word(s.status, s.doc.tasks.is_empty()).map_or_else(SharedString::new, |w| word(&words, w).into()));
        data.set_refocus(s.refocus);
    });
}

fn put_list(data: &TodayData, s: &State, at: NaiveDateTime, words: &[SharedString]) {
    let running = s.focus_end.is_some_and(|end| end > now_ms());
    let queue = list::queue(&s.doc, at);
    let hero = shown_hero(&s.doc, s.edit.as_deref(), at);
    let rest: Vec<&Task> = queue.into_iter().filter(|t| hero.is_none_or(|h| h.id != t.id)).collect();
    let phase = phase(&s.doc, hero, running, at);
    data.set_phase(phase);
    data.set_solo(rest.is_empty());
    data.set_rest(rest.len() as i32);
    data.set_open(list::open_count(&s.doc) as i32);
    data.set_done(list::done_list(&s.doc).len() as i32);
    data.set_hero(hero.map_or_else(TodayRow::default, |t| row(s, t, at, words)));
    // Idle: the chosen length. A running round keeps its own.
    data.set_focus_minutes(if running { s.focus_min } else { crate::panels::focus::length(s.focus_min) } as i32);
    let secs = s.focus_end.map_or(0, |end| (end - now_ms() + 999) / 1000).max(0);
    data.set_countdown(format!("{:02}:{:02}", secs / 60, secs % 60).into());
    data.set_progress(if phase == 3 { (1.0 - secs as f32 / (s.focus_min.max(1) * 60) as f32).clamp(0.0, 1.0) } else { 0.0 });
    NEXT.with(|m| sync(m, rest.iter().take(2).map(|t| row(s, t, at, words)).collect()));
    let titles = ["today-g-today", "today-g-moved", "today-g-later", "today-g-done"];
    let entries = sections(&s.doc, s.show_done, at)
        .into_iter()
        .map(|(header, count, task)| TodayEntry {
            header,
            title: usize::try_from(header).ok().and_then(|i| titles.get(i)).map_or_else(SharedString::new, |_| data.get_groups().row_data(header as usize).unwrap_or_default()),
            count: count as i32,
            open: s.show_done,
            row: task.map_or_else(TodayRow::default, |t| row(s, t, at, words)),
        })
        .collect();
    ENTRIES.with(|m| sync(m, entries));
}

fn put_preview(data: &TodayData, s: &State, at: NaiveDateTime, words: &[SharedString]) {
    let editing = s.edit.is_some();
    let raw = if editing { &s.edit_draft } else { &s.draft };
    data.set_draft(s.draft.as_str().into());
    data.set_edit_draft(s.edit_draft.as_str().into());
    let p = (!raw.trim().is_empty()).then(|| parse::parse_task(raw, at, LANG.get()));
    // The words that were read; not for text that the parser had to rewrite, its places would be wrong.
    let marks: Vec<(&str, &str)> = p.as_ref().filter(|p| !editing && p.norm == *raw).map_or_else(Vec::new, |p| p.marks.iter().map(|(a, b)| (&p.norm[..*a], &p.norm[*a..*b])).collect());
    let mark = |i: usize| marks.get(i).copied().unwrap_or_default();
    data.set_mark_a_pre(mark(0).0.into());
    data.set_mark_a(mark(0).1.into());
    data.set_mark_b_pre(mark(1).0.into());
    data.set_mark_b(mark(1).1.into());
    let empty = p.as_ref().is_some_and(|p| p.text.is_empty() && !(editing && (p.has_time || p.has_day)));
    let shown = p.as_ref().filter(|_| !empty);
    let when = shown.map_or_else(String::new, |p| {
        let day = (p.has_day || p.has_time || p.rolled).then(|| day_label(p.date, at));
        [day, p.time.map(parse::hhmm)].into_iter().flatten().collect::<Vec<_>>().join(" · ")
    });
    // An edit shows its preview only when it changes the day or the time.
    let quiet = editing && when.is_empty();
    data.set_when(when.into());
    data.set_preview(shown.filter(|_| !quiet).map_or_else(SharedString::new, |p| p.text.as_str().into()));
    let problem = if empty {
        word(words, Word::ErrEmpty)
    } else if shown.is_some_and(|p| p.past) {
        word(words, Word::Passed)
    } else {
        ""
    };
    data.set_problem(problem.into());
    data.set_can_add(!editing && p.as_ref().is_some_and(|p| !p.text.is_empty()));
}
