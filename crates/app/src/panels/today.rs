//! Today and See all: the to-do list (mimi-1.2: today.ts). The list rules and the parser are in mimi-core (todo);
//! this module keeps the working copy, saves it after every change and puts it into the panel. See all
//! (today_all.rs) shows the same data.

use super::{Def, job};
use crate::backend::Backend;
use crate::events::{self, Ev};
use crate::log::note;
use crate::{Act, Nav, PanelWindow, TodayData};
use chrono::{Local, NaiveDateTime, Timelike};
use mimi_core::events::Emit;
use mimi_core::focus;
use mimi_core::todo::{self, Bind, Doc, Out, list, parse};
use serde_json::{Value, json};
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::RefCell;
use std::time::Duration;

#[path = "today_notice.rs"]
mod notice_card;
#[path = "today_view.rs"]
mod view;

pub const DEF: Def = Def { start, wire, fill, event, card: notice_card::card, answer: notice_card::answer, closed, height, ..Def::NONE };

thread_local! {
    /// The parser's patterns are built (they take about 25 MB, so only once a text field of Today is used).
    static WARM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Today or "See all" is the page. Not "the window shows it": a window that fades out still does.
    static SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FORGET: slint::Timer = slint::Timer::default();
}

fn fill(ui: &crate::PanelWindow, ctx: &super::Ctx) {
    SHOWN.set(true);
    view::fill(ui, ctx);
    TALL.set(ui.global::<crate::TodayData>().get_tall());
}

thread_local! {
    /// The height that the last fill gave the main page; 0: not filled yet.
    static TALL: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

fn height() -> Option<f32> {
    Some(TALL.get()).filter(|tall| *tall > 0.0)
}

/// A text field has the focus: the patterns are built now, on a thread, not at the first typed letter.
fn field_focused() {
    if !WARM.replace(true) {
        std::thread::spawn(parse::warm);
    }
}

/// The panel goes away. Not at once: "See all" and back come through here too.
pub(super) fn closed() {
    SHOWN.set(false);
    FORGET.with(|t| {
        t.start(slint::TimerMode::SingleShot, std::time::Duration::from_millis(700), || {
            if !SHOWN.get() {
                parse::forget();
                WARM.set(false);
            }
        });
    });
}

/// A task is typed or in edit, and not kept yet.
pub fn unkept() -> bool {
    with(|s| !s.draft.trim().is_empty() || s.edit.is_some())
}

/// The words with a number or a name in them, and those that the toast says. The order of TodayData.words.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Word {
    In,
    InLessThanMinute,
    Days,
    Hours,
    Minutes,
    Done,
    MovedToEnd,
    MovedToTomorrow,
    Removed,
    Added,
    AddedFor,
    Stopped,
    Snoozed,
    FocusStarted,
    MovedOver,
    Saved,
    Full,
    Busy,
    Newer,
    Unreadable,
    Failed,
    Damaged,
    Repaired,
    Restored,
    Undo,
    TomorrowKey,
    ErrEmpty,
    Passed,
    // the due card
    DoneKey,
    LaterKey,
    OpenKey,
    DueOne,
    DueFew,
    DueMany,
    AwayOne,
    AwayFew,
    AwayMany,
}

#[derive(Clone, PartialEq, Debug)]
enum Key {
    Undo,
    Tomorrow(String),
}

/// The line that takes the place of the input bar for a few seconds.
#[derive(Clone)]
struct Toast {
    word: Word,
    /// What replaces {n}, {time} or {d}.
    arg: String,
    keys: Vec<Key>,
    ms: u64,
}

#[derive(Default)]
struct State {
    doc: Doc,
    undo: Vec<list::Snap>,
    /// The revision of the list that the next save is based on.
    rev: u64,
    /// "ok", "newer", "unreadable" or "failed".
    status: &'static str,
    toast: Option<Toast>,
    /// The message of the start, until the panel shows.
    message: Option<(Word, String)>,
    draft: String,
    /// The id of the task in edit and its text.
    edit: Option<String>,
    edit_draft: String,
    show_done: bool,
    /// The end of the running focus session (ms since 1970) and its length.
    focus_end: Option<i64>,
    focus_min: u32,
    /// Tasks that joined from a file which could not be read at start: Undo must not take them away.
    joined: Vec<String>,
    /// The last save failed: it is tried again, and the panel says so.
    dirty: bool,
    retry_ms: u64,
    /// Counts the ends of an edit: the panel takes the keys back.
    refocus: i32,
    /// Due notices whose card is waiting or shows.
    due: Vec<notice_card::Due>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    static EMIT: RefCell<Option<Emit>> = const { RefCell::new(None) };
    static TOAST_END: Timer = Timer::default();
    static RETRY: Timer = Timer::default();
    static TICK: Timer = Timer::default();
}

fn with<R>(work: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(work)
}

fn now() -> NaiveDateTime {
    Local::now().naive_local()
}

fn now_ms() -> i64 {
    Local::now().timestamp_millis()
}

// ---- start and events ----

fn start(backend: &Backend) {
    EMIT.set(Some(backend.emit.clone()));
    // The one place that starts the timer's thread; the Focus panel and the Kiln share its round.
    focus::spawn(&backend.dir, &backend.emit);
    let unseen = read_focus();
    // Only the first reader of the core's status hears of it: the break card is Focus's.
    if unseen {
        super::focus::ended_while_closed();
    }
    load(0);
    with(|s| {
        s.retry_ms = 2000;
        settle_bind(s, unseen);
    });
}

/// A session that ran out while Mimi was closed asks now; one that was stopped drops its link.
fn settle_bind(s: &mut State, unseen: bool) {
    let running = s.focus_end.is_some();
    if let Some(b) = s.doc.bind.as_mut().filter(|b| b.state == "run" && !running) {
        if unseen {
            b.state = "ask".into()
        } else {
            s.doc.bind = None
        }
        save(s);
    }
}

/// What the panel says first: a problem with the file, else how many tasks the new day moved.
fn start_message(state: &str, note: &str, moved: usize) -> Option<(Word, String)> {
    let word = match (state, note) {
        ("newer", _) => Word::Newer,
        ("unreadable", _) => Word::Unreadable,
        (_, "restored") => Word::Restored,
        (_, "damaged") => Word::Damaged,
        (_, "repaired") => Word::Repaired,
        _ if moved > 0 => return Some((Word::MovedOver, moved.to_string())),
        _ => return None,
    };
    Some((word, String::new()))
}

/// Takes the list from the core, at start and after a new day. moved_now: tasks that the new day moved while the
/// app ran (the event says it; the core keeps a count only for a start).
fn load(moved_now: usize) {
    let out = todo::today_load();
    let moved = out.moved.max(moved_now);
    with(|s| {
        s.message = start_message(out.state, out.note, moved);
        // A later Mimi owns the file: the copy in memory, with its changes, stays.
        if !(s.status == "newer" && out.state == "newer") {
            s.doc = out.doc;
        }
        (s.status, s.rev) = (out.state, out.rev);
    });
}

/// Reads the focus timer. True: a session ended while Mimi was closed.
fn read_focus() -> bool {
    let status = serde_json::to_value(focus::focus_status()).unwrap_or_default();
    with(|s| {
        s.focus_end = status["end_at"].as_i64().filter(|end| *end > now_ms());
        s.focus_min = status["len_min"].as_u64().unwrap_or(25) as u32;
    });
    status["unseen"].as_bool().unwrap_or(false)
}

fn event(name: &str, value: &Value) {
    match name {
        "today-due" => notice_card::arrived(value["kind"].as_str().unwrap_or_default().to_owned(), value["id"].as_str().map(str::to_owned), value["count"].as_u64().unwrap_or(1) as usize),
        // "local": our own echo after a save, for the tile of Home.
        "today-day" if value["local"] != true => {
            with(|s| {
                s.undo.clear();
                s.toast = None;
            });
            load(value["moved"].as_u64().unwrap_or(0) as usize);
            with(|s| {
                drop_gone_edit(s);
                notice_card::sweep(s);
            });
            // With Today away the line waits for `opened`: a toast that nobody sees would use it up.
            if on_screen() {
                todo::today_seen();
                with(|s| {
                    if let Some((word, arg)) = s.message.take() {
                        show(s, word, arg, Vec::new(), 8000);
                    }
                });
            }
        }
        // The session ended long ago (the PC slept): no "Is it done?", the link goes.
        "focus-lapsed" => job(|_| {
            read_focus();
            with(|s| {
                if s.doc.bind.as_ref().is_some_and(|b| b.state == "run") {
                    clear_bind(s);
                }
            });
        }),
        // The list is written off the UI thread: the result arrives here.
        "todo-save" => {
            let ok = value["ok"] != false;
            job(move |_| {
                with(|s| {
                    if !ok {
                        if !s.dirty {
                            s.dirty = true;
                            warn(s, Word::Failed, 8000);
                        }
                        retry(s);
                    } else if s.dirty {
                        (s.dirty, s.retry_ms) = (false, 2000);
                        RETRY.with(Timer::stop);
                        warn(s, Word::Saved, 3000);
                    }
                });
            })
        }
        // focus.json was held and is free again: its timer is here now.
        "focus-state" => job(|_| {
            let unseen = read_focus();
            with(|s| settle_bind(s, unseen));
        }),
        "focus-done" => job(|_| {
            read_focus();
            with(|s| {
                if let Some(b) = s.doc.bind.as_mut().filter(|b| b.state == "run") {
                    b.state = "ask".into();
                    save(s);
                }
            });
        }),
        _ => {}
    }
}

fn wire(ui: &PanelWindow) {
    view::wire_models(ui);
    let data = ui.global::<TodayData>();
    data.on_opened(|| job(|_| opened()));
    data.on_field_focused(field_focused);
    data.on_act(|action, id| job(move |_| act(&action, &id)));
    data.on_typed(|text| job(move |_| typed(&text)));
    data.on_submit(|| job(|_| submit()));
    data.on_edit_typed(|text| job(move |_| with(|s| s.edit_draft = text.chars().take(todo::MAX_TITLE).collect())));
    data.on_example(|text| job(move |_| typed(&text)));
    data.on_toast_key(|i| job(move |_| toast_key(i.max(0) as usize)));
    data.on_toast_close(|| job(|_| with(|s| s.toast = None)));
    // Esc of 1.2: leave an edit, then clear the typed text, then the island's own rule (leave the field, back, close).
    // ponytail: the island has no hook for this, so its handler is replaced here; only one panel can do that.
    let weak = ui.as_weak();
    ui.global::<Act>().on_esc(move || {
        let Some(ui) = weak.upgrade() else { return };
        let in_field = ui.global::<Nav>().get_in_field();
        if is_today(&ui) {
            if with(|s| s.edit.is_some()) {
                return job(|_| act("cancel", ""));
            }
            if in_field && with(|s| !s.draft.is_empty()) {
                return job(|_| typed(""));
            }
        }
        events::push(Ev::Esc(in_field));
    });
    tick(ui);
}

/// A page of Today is up.
fn on_screen() -> bool {
    SHOWN.get()
}

fn is_today(ui: &PanelWindow) -> bool {
    let page = ui.get_page();
    ["today", "today-all"].iter().any(|n| super::index(n).is_some_and(|i| i as i32 == page))
}

/// Once a second while the window lives: a new minute, the countdown, a task that came due.
fn tick(ui: &PanelWindow) {
    let weak = ui.as_weak();
    let mut last = (0, false, 0);
    TICK.with(|t| {
        t.start(TimerMode::Repeated, Duration::from_millis(1000), move || {
            let Some(ui) = weak.upgrade() else { return TICK.with(Timer::stop) };
            if !is_today(&ui) {
                return;
            }
            let at = now();
            let mark = with(|s| {
                let due = s.doc.tasks.iter().any(|t| list::is_due(t, at));
                let left = s.focus_end.map_or(0, |end| (end - now_ms()) / 1000);
                (at.hour() * 60 + at.minute(), due, left)
            });
            if mark != std::mem::replace(&mut last, mark) {
                job(|_| {});
            }
        });
    });
}

/// A page of Today has come up.
fn opened() {
    read_focus();
    let message = with(|s| {
        // An edit that a ring took the page from stays, as long as its task does.
        drop_gone_edit(s);
        // One more try for a save that failed, or for a file that was held when it was read.
        if s.dirty || s.status == "unreadable" {
            save(s);
        }
        s.message.take().filter(|(word, _)| *word != Word::Unreadable || s.status == "unreadable")
    });
    if let Some((word, arg)) = message {
        todo::today_seen();
        with(|s| show(s, word, arg, Vec::new(), 8000));
    }
}

// ---- the toast ----

fn show(s: &mut State, word: Word, arg: String, keys: Vec<Key>, ms: u64) {
    s.toast = Some(Toast { word, arg, keys, ms });
    TOAST_END.with(|t| {
        t.start(TimerMode::SingleShot, Duration::from_millis(ms), || {
            job(|_| with(|s| s.toast = None));
        });
    });
}

/// A warning shows at once, but it must not take the keys of the toast it replaces: it keeps them.
fn warn(s: &mut State, word: Word, ms: u64) {
    let (keys, keep) = s.toast.as_ref().map_or((Vec::new(), 0), |t| (t.keys.clone(), t.ms));
    let ms = if keys.is_empty() { ms } else { ms.max(keep) };
    show(s, word, String::new(), keys, ms);
}

fn toast_key(i: usize) {
    let key = with(|s| {
        let key = s.toast.as_ref().and_then(|t| t.keys.get(i).cloned());
        s.toast = None;
        key
    });
    match key {
        Some(Key::Undo) => act("undo", ""),
        Some(Key::Tomorrow(id)) => act("tomorrow", &id),
        None => {}
    }
}

// ---- saving ----

/// Writes the list. A change is final at once; a failed write keeps it in memory and tries again.
fn save(s: &mut State) {
    let mut doc = s.doc.clone();
    doc.rev = s.rev;
    let out = todo::today_save(doc);
    adopt(s, out);
}

fn adopt(s: &mut State, out: Out) {
    (s.status, s.rev) = (out.state, out.rev);
    match out.state {
        "failed" | "unreadable" => {
            let first = !s.dirty;
            s.dirty = true;
            if first {
                warn(s, Word::Failed, 8000);
            }
            note!("today: not saved, state={}", out.state);
            retry(s);
        }
        "ok" if s.dirty => {
            (s.dirty, s.retry_ms) = (false, 2000);
            RETRY.with(Timer::stop);
            warn(s, Word::Saved, 3000); // the keys of the toast that shows stay
        }
        _ => {}
    }
    // A day change ends the old Undo steps.
    if out.moved > 0 {
        s.undo.clear();
        s.toast = None;
    }
    if out.merged > 0 {
        let known: Vec<&str> = s.doc.tasks.iter().map(|t| t.id.as_str()).collect();
        let new: Vec<String> = out.doc.tasks.iter().filter(|t| !known.contains(&t.id.as_str())).map(|t| t.id.clone()).collect();
        s.joined.extend(new);
    }
    if out.state == "newer" {
        warn(s, Word::Newer, 8000);
    }
    s.doc = out.doc;
    notice_card::sweep(s);
    // Home reads the count of its tile from this event.
    // ponytail: the island has no other way in; a "local" one is our own.
    let tile = json!({ "local": true, "doc": &s.doc });
    EMIT.with_borrow(|emit| {
        if let Some(emit) = emit {
            emit("today-day", tile);
        }
    });
}

/// 2 s, 4 s ... 30 s.
fn retry(s: &mut State) {
    let wait = s.retry_ms.max(2000);
    s.retry_ms = (wait * 2).min(30_000);
    RETRY.with(|t| {
        t.start(TimerMode::SingleShot, Duration::from_millis(wait), || {
            job(|_| {
                with(|s| {
                    if s.dirty {
                        save(s);
                    }
                });
            });
        });
    });
}

/// One change: snapshot, change, save. An older Undo key goes: it must only ever undo what its toast names.
fn mutate(s: &mut State, change: impl FnOnce(&mut Doc) -> bool) -> bool {
    let before = list::snapshot(&s.doc);
    if !change(&mut s.doc) {
        return false;
    }
    s.toast = None;
    list::push(&mut s.undo, before);
    save(s);
    true
}

// ---- actions ----

fn typed(text: &str) {
    with(|s| {
        s.draft = text.chars().take(todo::MAX_TITLE).collect();
        // Typing puts a toast away, so that the field shows.
        s.toast = None;
    });
}

/// The words on screen (0 EN, 1 RU, 2 AZ): the parser tries them first. Set by each fill.
fn lang() -> usize {
    view::LANG.get()
}

fn submit() {
    let at = now();
    with(|s| {
        let p = parse::parse_task(&s.draft, at, lang());
        if p.text.is_empty() {
            return;
        }
        if list::open_count(&s.doc) >= list::MAX_OPEN {
            return show(s, Word::Full, list::MAX_OPEN.to_string(), Vec::new(), 6000);
        }
        if mutate(s, |d| list::add(d, &p).is_some()) {
            s.draft.clear();
            let when = (p.date != at.date() || p.time.is_some()).then(|| {
                let time = p.time.map_or_else(String::new, |m| format!(" {}", parse::hhmm(m)));
                (p.date, time)
            });
            // Also after a failed save: Undo must stay at hand, and the "!" mark says that it is not saved.
            match when {
                Some((date, time)) => {
                    let day = view::day_label(date, at);
                    show(s, Word::AddedFor, format!("{day}{time}"), vec![Key::Undo], 6000);
                }
                None => show(s, Word::Added, String::new(), vec![Key::Undo], 6000),
            }
        }
    });
}

fn say(s: &mut State, word: Word, keys: Vec<Key>) {
    show(s, word, String::new(), keys, 6000);
}

fn act(action: &str, id: &str) {
    let at = now();
    with(|s| match action {
        "done" => {
            if mutate(s, |d| list::finish(d, id, at)) {
                say(s, Word::Done, vec![Key::Undo]);
            }
        }
        "untick" => {
            mutate(s, |d| list::unfinish(d, id, at));
        }
        "focus" => start_focus(s, id),
        "stop" => {
            super::focus::stop_round();
            s.focus_end = None;
            clear_bind(s);
            say(s, Word::Stopped, Vec::new());
        }
        "notyet" => clear_bind(s),
        "later" => {
            let mut went = None;
            if mutate(s, |d| {
                went = list::later(d, id, at);
                went.is_some()
            }) {
                match went {
                    Some(list::Later::End) => say(s, Word::MovedToEnd, vec![Key::Tomorrow(id.to_owned()), Key::Undo]),
                    _ => say(s, Word::MovedToTomorrow, vec![Key::Undo]),
                }
            }
        }
        "tomorrow" => {
            if mutate(s, |d| list::to_tomorrow(d, id, at)) {
                say(s, Word::MovedToTomorrow, vec![Key::Undo]);
            }
        }
        "snooze" => {
            let mut time = None;
            if mutate(s, |d| {
                time = list::snooze(d, id, at);
                time.is_some()
            }) {
                show(s, Word::Snoozed, time.unwrap_or_default(), vec![Key::Undo], 6000);
            }
        }
        "edit" => {
            if let Some(t) = list::find(&s.doc, id) {
                s.edit_draft = t.text.clone();
                s.edit = Some(t.id.clone());
                s.toast = None;
            }
        }
        "cancel" => end_edit(s),
        "save" => {
            // The key of the row or Enter: the task in edit.
            let Some(editing) = s.edit.clone() else { return };
            let p = parse::parse_task(&s.edit_draft, at, lang());
            end_edit(s);
            mutate(s, |d| list::edit(d, &editing, &p));
        }
        "del" => {
            if mutate(s, |d| list::remove(d, id)) {
                say(s, Word::Removed, vec![Key::Undo]);
            }
        }
        "pin" => {
            mutate(s, |d| list::pin(d, id, at));
        }
        "showdone" => s.show_done = !s.show_done,
        "undo" => undo(s),
        _ => {}
    });
}

/// A new day can take the task in edit away (done yesterday); else the edit stays.
fn drop_gone_edit(s: &mut State) {
    if s.edit.as_deref().is_some_and(|id| list::find(&s.doc, id).is_none()) {
        end_edit(s);
    }
}

fn end_edit(s: &mut State) {
    if s.edit.take().is_some() {
        s.refocus += 1;
    }
}

fn undo(s: &mut State) {
    // Tasks that joined after the snapshot stay.
    let keep: Vec<todo::Task> = s.doc.tasks.iter().filter(|t| t.done.is_none() && s.joined.contains(&t.id)).cloned().collect();
    if !list::pop(&mut s.undo, &mut s.doc) {
        return;
    }
    for t in keep {
        if list::find(&s.doc, &t.id).is_none() {
            s.doc.tasks.push(t);
        }
    }
    s.toast = None;
    save(s);
}

fn start_focus(s: &mut State, id: &str) {
    if s.focus_end.is_some_and(|end| end > now_ms()) {
        return say(s, Word::Busy, Vec::new());
    }
    if list::find(&s.doc, id).is_none() {
        return;
    }
    if !super::focus::start_round() {
        return;
    }
    let Some((end, len)) = super::focus::round() else { return };
    (s.focus_end, s.focus_min) = (Some(end), len);
    s.doc.bind = Some(Bind { id: id.to_owned(), state: "run".into() });
    s.toast = None;
    save(s);
    show(s, Word::FocusStarted, s.focus_min.to_string(), Vec::new(), 6000);
}

/// The round of a task is over and the question "Is it done?" is open.
pub(super) fn asking() -> bool {
    with(|s| s.doc.bind.as_ref().is_some_and(|b| b.state == "ask"))
}

/// The answer from the break card.
pub(super) fn answer_ask(yes: bool) {
    job(move |_| {
        let id = with(|s| s.doc.bind.as_ref().filter(|b| b.state == "ask").map(|b| b.id.clone()));
        if let Some(id) = id {
            act(if yes { "done" } else { "notyet" }, &id);
        }
    });
}

fn clear_bind(s: &mut State) {
    if s.doc.bind.take().is_some() {
        save(s);
    }
}

#[cfg(test)]
#[path = "today_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "today_keys_tests.rs"]
mod keys_tests;
