//! Alarms (mimi-1.2: alarm.ts, alarm-list.ts, alarm-edit.ts, alarm-ring.ts): the list, the edit form, the ring and
//! the short notices, over the core's alarm service. The window lives only while it shows: the state is kept here.

use super::{Ctx, Def};
use crate::backend::Backend;
use crate::notice;
use crate::{AlarmData, AlarmRow, Nav, PanelWindow};
pub use alarm_actions::silence_ring;
use alarm_actions::{answer, back, closed, event, wire};
use alarm_form::Draft;
use alarm_text::{Words, put};
use chrono::{Local, Timelike};
use mimi_core::alarms::{self, Alarm, cmd};
use mimi_core::audio;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{GetTimeFormatEx, TIME_NOSECONDS};
use windows::core::PCWSTR;

mod alarm_actions;
mod alarm_form;
mod alarm_parse;
mod alarm_sound;
pub mod alarm_text;

pub const DEF: Def = Def { start, wire, fill, event, height: || Some(height()), pinned: ringing, hold: || false, back, closed, card, answer };

const NAME: &str = "alarm";
/// A form that was left open comes back within this time (mimi-1.2: Ctrl+Alt+T parks it).
pub(super) const PARKED_MS: i64 = 10 * 60_000;
/// The list shows 2 rows, "More" 3, then it scrolls.
const FOLD: usize = 2;
const ROWS: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
enum View {
    List,
    Edit,
    Ring,
}

#[derive(Clone, PartialEq, Debug)]
enum Kind {
    Soon,
    Near,
    Missed,
    Stopped,
    Snoozed,
    /// alarms.json could not be written.
    Unsaved,
    /// alarms.json could not be read and was put aside.
    Damaged,
}

#[derive(Clone)]
struct Notice {
    kind: Kind,
    label: String,
    at: i64,
}

#[derive(Default)]
struct State {
    draft: Option<Draft>,
    /// When the panel closed over an open form.
    parked: Option<i64>,
    /// The name field of this window has the form's text.
    named: bool,
    /// A refused save, shown in place of "Rings in ...".
    refused: Option<&'static str>,
    expanded: bool,
    /// The cards posted to notice.rs, by their id there: "soon:<alarm>", "stopped", ...
    /// The stores whose last save failed ("alarm-save", ...).
    failing: Vec<String>,
    /// (id, when it was posted, what it says)
    cards: Vec<(String, i64, Notice)>,
    /// The alarm that rings and when the ring was first seen here.
    ring: Option<(String, i64)>,
    /// The ring whose wail was started: only the core's "alarms" event sets it, so a fill cannot keep a ring silent.
    sounding: Option<String>,
    /// The line after a save: its time and until when it shows.
    said: Option<(i64, Vec<u8>, i64)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    static ROW_MODEL: Rc<VecModel<AlarmRow>> = Rc::default();
}

fn now_ms() -> i64 {
    alarms::now_ms()
}

/// The core's alarm thread and the volume thread behind it, in this app's own data folder. Audio first (HOST-DUTIES).
fn start(backend: &Backend) {
    // The volume thread may sleep until the level bars ask for the sound level (island/strip.rs).
    audio::meter(false);
    audio::spawn(&backend.dir, backend.emit.clone());
    alarms::spawn(&backend.dir, &backend.emit);
}

/// Before the app ends: silence, then the volume back.
pub fn stop_sounds() {
    alarm_sound::stop();
    audio::restore_blocking(std::time::Duration::from_millis(300));
}

/// An alarm form is open, or waits to come back.
pub fn typed() -> bool {
    STATE.with_borrow(|s| s.draft.is_some() && s.parked.is_none_or(|at| now_ms() - at <= PARKED_MS))
}

/// A new form, or none, for the tests of island/hover.rs.
#[cfg(test)]
pub fn test_form(open: bool) {
    STATE.with_borrow_mut(|s| (s.draft, s.parked) = (open.then(|| Draft::new(None, Local::now())), None));
}

pub fn ringing() -> bool {
    alarms::RINGING.load(std::sync::atomic::Ordering::SeqCst)
}

fn view_of(s: &State) -> View {
    if ringing() {
        View::Ring
    } else if s.draft.is_some() && s.parked.is_none() {
        View::Edit
    } else {
        View::List
    }
}

/// (rows under the next alarm, rows on screen)
fn rows_shown(list: &[Alarm], expanded: bool) -> (usize, usize) {
    let rest = alarm_text::later(list, alarm_text::pick_next(list)).len();
    let cap = if rest <= FOLD {
        rest
    } else if expanded {
        ROWS.min(rest)
    } else {
        FOLD
    };
    (rest, cap)
}

/// The height of the list view; the places are those of alarm-list.slint. `lines`: the warnings under the rows.
fn list_height(list: &[Alarm], expanded: bool, lines: usize) -> f32 {
    let (rest, shown) = rows_shown(list, expanded);
    let top = if alarm_text::pick_next(list).is_some() {
        140
    } else if list.is_empty() {
        136
    } else {
        56
    };
    (top + shown * 48 + if rest > FOLD { 32 } else { 0 } + lines * 36 + 12) as f32
}

/// The list stands this far down, under the section row (ui/panels/alarm.slint).
const ROW_H: f32 = 36.0;

fn height_of(s: &State, view: View, list: &[Alarm]) -> f32 {
    let unsaved = alarms::unsaved();
    let warning = if unsaved { 40.0 } else { 0.0 };
    match view {
        // The calendar line (meeting-cal.slint) gives way when three rows and the warning fill the panel.
        View::List => list_height(list, s.expanded, usize::from(unsaved)) + if unsaved && s.expanded { 0.0 } else { 36.0 } + ROW_H,
        View::Edit => 330.0 + warning,
        View::Ring => 232.0 + warning,
    }
}

fn height() -> f32 {
    let list = cmd::alarms_list();
    STATE.with_borrow(|s| height_of(s, view_of(s), &list))
}

fn words(ui: &PanelWindow) -> Words {
    let d = ui.global::<AlarmData>();
    let s = |v: SharedString| String::from(v);
    let week = d.get_w_weekday();
    Words {
        weekday: std::array::from_fn(|i| week.row_data(i).map_or_else(String::new, s)),
        today: s(d.get_w_today()),
        tomorrow: s(d.get_w_tomorrow()),
        every_day: s(d.get_w_every_day()),
        weekdays: s(d.get_w_weekdays()),
        u_d: s(d.get_w_u_d()),
        u_h: s(d.get_w_u_h()),
        u_min: s(d.get_w_u_min()),
        in_t: s(d.get_w_in()),
        in_lt_min: s(d.get_w_in_lt_min()),
        rings_in: s(d.get_w_rings_in()),
        rings_lt_min: s(d.get_w_rings_lt_min()),
        default_label: s(d.get_w_default_label()),
    }
}

/// English keeps the PC's own clock style (12 or 24 h); Russian and Azerbaijani always 24 h. (digits, AM or PM)
fn clock(at: i64, lang: i32) -> (String, String) {
    let t = alarm_text::local(at);
    if Backend::words(lang) == 0 {
        let st = SYSTEMTIME { wHour: t.hour() as u16, wMinute: t.minute() as u16, ..Default::default() };
        let mut buf = [0u16; 32];
        // SAFETY: a valid time and buffer; no locale name means the user's own.
        let n = unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&st), PCWSTR::null(), Some(&mut buf)) };
        if n > 1 {
            let (hm, ap) = split_clock(&String::from_utf16_lossy(&buf[..n as usize - 1]));
            return (two_digit_hour(hm), ap);
        }
    }
    (format!("{:02}:{:02}", t.hour(), t.minute()), String::new())
}

/// "0:05" reads "00:05" and "3:25" reads "03:25": mimi-1.2 asks for a two-digit hour (alarm-util.ts clock).
fn two_digit_hour(hm: String) -> String {
    if hm.find(':') == Some(1) { format!("0{hm}") } else { hm }
}

/// "3:25 PM" -> ("3:25", "PM").
fn split_clock(text: &str) -> (String, String) {
    let (digits, rest): (Vec<&str>, Vec<&str>) = text.split_whitespace().partition(|p| p.starts_with(|c: char| c.is_ascii_digit()));
    (digits.join(" "), rest.join(" "))
}

pub(crate) fn whole_clock(at: i64, lang: i32) -> String {
    let (hm, ap) = clock(at, lang);
    if ap.is_empty() { hm } else { format!("{hm} {ap}") }
}

/// What the card on More shows: "Today · 15:25" for a screen reader, the day under the name, the clock for the digits.
pub fn home_card(ui: &PanelWindow, lang: i32) -> Option<(String, String, String, String)> {
    let list = cmd::alarms_list();
    let next = alarm_text::pick_next(&list)?;
    let (when, day, time) = card_lines(next, clock(next.at, lang), Local::now(), &words(ui));
    Some((next.label.clone(), when, day, time))
}

/// (when, day, time). The digits have no AM/PM: it goes after the day.
fn card_lines(next: &Alarm, (hm, ap): (String, String), now: chrono::DateTime<Local>, w: &Words) -> (String, String, String) {
    let when = alarm_text::when_text(&next.days, next.at, now, w);
    let mut day = alarm_text::day_label(alarm_text::local(next.at).date_naive(), now.date_naive(), w);
    let mut all = format!("{when} · {hm}");
    if !ap.is_empty() {
        day = format!("{day} · {ap}");
        all = format!("{all} {ap}");
    }
    (all, day, hm)
}

fn row(a: &Alarm, lang: i32, w: &Words, calendar: &str) -> AlarmRow {
    let (time, ampm) = clock(a.at, lang);
    let mut meta = alarm_text::when_text(&a.days, a.at, Local::now(), w);
    if a.source == "calendar" {
        meta = format!("{meta}, {calendar}");
    }
    AlarmRow { id: a.id.as_str().into(), time: time.into(), ampm: ampm.into(), name: a.label.as_str().into(), meta: meta.into(), on: !a.off }
}

/// Puts the rows into the kept model, changing only what differs: a rebuilt row would lose the focus.
fn sync(model: &VecModel<AlarmRow>, rows: Vec<AlarmRow>) {
    if model.row_count() != rows.len() {
        return model.set_vec(rows);
    }
    for (i, r) in rows.into_iter().enumerate() {
        if model.row_data(i).as_ref() != Some(&r) {
            model.set_row_data(i, r);
        }
    }
}

fn fill(ui: &PanelWindow, ctx: &Ctx) {
    let d = ui.global::<AlarmData>();
    let w = words(ui);
    let list = cmd::alarms_list();
    let now = Local::now();
    crate::panels::meeting::shared(ui, ctx);
    STATE.with_borrow_mut(|s| {
        if s.parked.is_some_and(|at| now_ms() - at > PARKED_MS) {
            (s.draft, s.parked) = (None, None);
        }
        // The panel shows again: a parked form comes back.
        s.parked = None;
        let view = view_of(s);
        if d.get_view() != view as i32 {
            d.set_view(view as i32);
            // The focused control of the old view is gone: the keys go to the window again.
            ui.global::<Nav>().set_in_field(false);
            ui.invoke_blur();
            s.named = false;
        }
        d.set_unsaved(alarms::unsaved());
        d.set_damaged(alarms::damaged());
        match view {
            View::List => fill_list(&d, s, &list, ctx.lang, &w),
            View::Edit => {
                let Some(draft) = &s.draft else { return };
                if !std::mem::replace(&mut s.named, true) {
                    d.set_name(draft.name.as_str().into());
                }
                d.set_is_new(draft.id.is_none());
                d.set_read_only(draft.read_only);
                d.set_hour(format!("{:02}", draft.mins / 60).into());
                d.set_minute(format!("{:02}", draft.mins % 60).into());
                d.set_once(draft.days.is_empty());
                d.set_day_label(alarm_text::day_label(draft.date(), now.date_naive(), &w).into());
                d.set_days_on(ModelRc::new(VecModel::from(alarm_text::CIRCLES.iter().map(|c| draft.days.contains(c)).collect::<Vec<_>>())));
                let chips: Vec<SharedString> = alarm_text::CIRCLES.iter().map(|c| chip(&w.weekday[usize::from(*c)], ctx.lang).into()).collect();
                d.set_day_chips(ModelRc::new(VecModel::from(chips)));
                d.set_repeat(alarm_text::kind_of(&draft.days) as i32);
                let at = draft.target(now);
                let passed = at <= now.timestamp_millis();
                let refused = s.refused.map(|why| match why {
                    "gone" => d.get_w_gone(),
                    "passed" => d.get_w_passed_dot(),
                    _ => d.get_w_refused(),
                });
                d.set_note_bad(refused.is_some() || (passed && !draft.read_only));
                d.set_note(refused.unwrap_or_else(|| {
                    if draft.read_only {
                        d.get_w_cal_readonly()
                    } else if passed {
                        d.get_w_passed()
                    } else {
                        alarm_text::rings_in(alarm_text::minutes_left(at, now.timestamp_millis()), &w).into()
                    }
                }));
            }
            View::Ring => {
                let Some(a) = list.iter().find(|a| a.stage == 3) else { return };
                if s.ring.as_ref().is_none_or(|r| r.0 != a.id) {
                    s.ring = Some((a.id.clone(), now_ms()));
                }
                let (hm, ap) = clock(a.at, ctx.lang);
                d.set_ring_time(hm.into());
                d.set_ring_ampm(ap.into());
                d.set_ring_title(a.label.as_str().into());
                let late = (now_ms() - a.at) / 60_000;
                let mut sub = alarm_text::when_text(&a.days, a.at, now, &w);
                if late >= 1 {
                    sub = format!("{sub} · {}", put(&d.get_w_late(), "n", late));
                }
                // A Join that did not work says why, and the ring goes on.
                d.set_ring_sub(crate::panels::meeting::ring(ui, ctx, a).unwrap_or(sub).into());
            }
        }
        // After the list, which may fold itself.
        d.set_h(height_of(s, view, &list) as i32);
    });
}

/// The words of this panel's card, gone when what it says is over.
fn card(ui: &PanelWindow, ctx: &Ctx, id: &str) -> Option<notice::Card> {
    let (posted, notice) = STATE.with_borrow(|s| s.cards.iter().find(|c| c.0 == id).map(|c| (c.1, c.2.clone())))?;
    let live = match notice.kind {
        // The alarm may have been deleted or switched off since.
        Kind::Soon | Kind::Near => cmd::alarms_list().iter().any(|a| id.ends_with(&format!(":{}", a.id)) && !a.off),
        Kind::Unsaved => STATE.with_borrow(|s| s.failing.iter().any(|f| alarm_actions::card_of(f) == notice.label)),
        _ => !stale(&notice.kind, now_ms() - posted),
    };
    let text = notice_text(&ui.global::<AlarmData>(), &notice, ctx.lang);
    live.then(|| notice::Card { text, keys: Vec::new(), secs: secs(&notice.kind) })
}

/// "Stopped" and "snoozed" speak of what was just done: not after they waited behind another card.
fn stale(kind: &Kind, age_ms: i64) -> bool {
    matches!(kind, Kind::Stopped | Kind::Snoozed) && age_ms > 10_000
}

/// How long a card stays; None: until it is closed, so that a missed alarm is seen.
fn secs(kind: &Kind) -> Option<u32> {
    match kind {
        Kind::Soon | Kind::Near | Kind::Unsaved => Some(8),
        Kind::Stopped | Kind::Snoozed => Some(3),
        Kind::Missed | Kind::Damaged => None,
    }
}

/// A name that leaves the time its room on the card.
fn short(label: &str) -> String {
    const MOST: usize = 30;
    if label.chars().count() <= MOST {
        return label.to_owned();
    }
    format!("{}…", label.chars().take(MOST - 1).collect::<String>().trim_end())
}

/// English day circles keep one letter; the others the short name with a capital.
fn chip(weekday: &str, lang: i32) -> String {
    let mut chars = weekday.chars();
    let first: String = chars.next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
    if Backend::words(lang) == 0 { first } else { first + chars.as_str() }
}

fn notice_text(d: &AlarmData, n: &Notice, lang: i32) -> String {
    let template = match n.kind {
        Kind::Soon => d.get_w_soon(),
        Kind::Near => d.get_w_near(),
        Kind::Missed => d.get_w_missed(),
        Kind::Stopped => d.get_w_go(),
        Kind::Snoozed => d.get_w_snoozed(),
        Kind::Unsaved => match n.label.as_str() {
            "alarm-save" => d.get_w_save_alarm(),
            "shelf-save" => d.get_w_save_shelf(),
            _ => d.get_w_save_failed(),
        },
        Kind::Damaged => d.get_w_damaged_card(),
    };
    let mut mins = alarm_text::minutes_left(n.at, now_ms());
    if n.kind == Kind::Near {
        mins = mins.max(1);
    }
    put(&put(&put(&template, "label", short(&n.label)), "time", whole_clock(n.at, lang)), "n", mins)
}

fn fill_list(d: &AlarmData, s: &mut State, list: &[Alarm], lang: i32, w: &Words) {
    let next = alarm_text::pick_next(list);
    let calendar = d.get_w_calendar();
    d.set_has_next(next.is_some());
    d.set_empty(list.is_empty());
    if let Some(a) = next {
        let mut shown = row(a, lang, w, &calendar);
        shown.meta = shown.meta.as_str().into();
        d.set_next(shown);
        d.set_countdown(alarm_text::countdown(alarm_text::minutes_left(a.at, now_ms()), w).into());
    }
    let rest = alarm_text::later(list, next);
    if rest.len() <= FOLD {
        s.expanded = false;
    }
    d.set_can_fold(rest.len() > FOLD);
    d.set_expanded(s.expanded);
    ROW_MODEL.with(|model| {
        sync(model, rest.iter().map(|a| row(a, lang, w, &calendar)).collect());
    });
    let on = list.iter().filter(|a| !a.off).count();
    let said = s.said.as_ref().filter(|x| x.2 > now_ms()).map(|(at, days, _)| format!("{} · {}", whole_clock(*at, lang), alarm_text::when_text(days, *at, Local::now(), w)));
    d.set_armed(said.unwrap_or_else(|| if on > 0 { put(&d.get_w_armed(), "n", on) } else { String::new() }).into());
}

#[cfg(test)]
#[path = "alarm_tests.rs"]
mod tests;
