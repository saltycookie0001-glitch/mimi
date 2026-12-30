//! What the owner and the core do to the alarm panel: the callbacks of AlarmData, and the core's events.

use super::alarm_form::{Draft, key_may_stop};
use super::alarm_text::Words;
use super::{Kind, NAME, Notice, ROW_MODEL, STATE, State, View, alarm_sound, alarm_text, now_ms, ringing, view_of, words};
use crate::events::{self, Ev};
use crate::log::note;
use crate::notice;
use crate::panels::job;
use crate::{AlarmData, PanelWindow};
use chrono::Local;
use mimi_core::alarms::{self, Alarm, cmd};
use serde_json::Value;
use slint::{ComponentHandle, ModelRc};

/// Runs `work` on the state, on the UI thread; the panel is filled again after it.
fn act(work: impl FnOnce(&mut State) + 'static) {
    job(move |_| STATE.with_borrow_mut(work));
}

fn edit_draft(work: impl FnOnce(&mut Draft) + 'static) {
    act(|s| {
        s.refused = None;
        if let Some(draft) = &mut s.draft {
            work(draft);
        }
    });
}

fn open_form(s: &mut State, alarm: Option<&Alarm>) {
    crate::panels::meeting::form_opened(alarm);
    s.draft = Some(Draft::new(alarm, Local::now()));
    (s.parked, s.refused, s.named) = (None, None, false);
}

fn close_form(s: &mut State) {
    (s.draft, s.parked, s.refused) = (None, None, None);
}

fn save(s: &mut State, name: String, w: &Words) {
    let Some(draft) = &mut s.draft else { return };
    draft.name = name;
    if draft.read_only {
        return;
    }
    let Some((label, at, days)) = draft.result(Local::now(), w) else {
        s.refused = Some("passed");
        return;
    };
    let done = match &draft.id {
        Some(id) => cmd::alarm_update(id.clone(), label, at, days),
        None => cmd::alarm_add(label, at, days),
    };
    match done {
        Ok(a) => {
            crate::panels::meeting::alarm_saved(&a);
            s.said = Some((a.at, a.days, now_ms() + 4_000));
            close_form(s);
        }
        Err(why) => {
            // The text is not logged: it may name the alarm.
            note!("alarm not saved: refused");
            s.refused = Some(if why.contains("gone") {
                "gone"
            } else if why.contains("passed") {
                "passed"
            } else {
                "refused"
            });
        }
    }
}

/// Stop or Snooze on the alarm that rings.
fn end_ring(s: &mut State, snooze: bool) {
    let list = cmd::alarms_list();
    let Some(a) = list.iter().find(|a| a.stage == 3) else { return };
    let now = now_ms();
    // Silence first: the save below may wait for a slow disk.
    alarm_sound::stop();
    let (kind, at) = if snooze {
        cmd::alarm_snooze(a.id.clone(), alarm_text::SNOOZE_MIN);
        (Kind::Snoozed, now + i64::from(alarm_text::SNOOZE_MIN) * 60_000)
    } else {
        cmd::alarm_done(a.id.clone());
        (Kind::Stopped, a.at)
    };
    (s.ring, s.sounding) = (None, None);
    // The panel gives way to a card that says what happened and leaves, also when it was open before the ring.
    let id = if kind == Kind::Snoozed { "snoozed" } else { "stopped" };
    post(s, id.to_owned(), Notice { kind, label: a.label.clone(), at });
    events::push(Ev::Open(notice::HOST.into()));
}

/// The ring ends because its meeting was joined.
pub fn silence_ring(id: String) {
    alarm_sound::stop();
    cmd::alarm_done(id);
    STATE.with_borrow_mut(|s| (s.ring, s.sounding) = (None, None));
}

/// Keeps what the card of this id says and puts it in the queue.
fn post(s: &mut State, id: String, what: Notice) {
    s.cards.retain(|c| c.0 != id);
    notice::post(NAME, &id);
    s.cards.push((id, now_ms(), what));
}

fn drop_card(s: &mut State, id: &str) {
    s.cards.retain(|c| c.0 != id);
    notice::retract(NAME, id);
}

/// The warnings before an alarm are over once it rings or was missed.
fn drop_warnings(s: &mut State, alarm: &str) {
    for kind in ["soon", "near"] {
        drop_card(s, &format!("{kind}:{alarm}"));
    }
}

pub fn wire(ui: &PanelWindow) {
    STATE.with_borrow_mut(|s| s.named = false);
    let d = ui.global::<AlarmData>();
    d.set_view(-1);
    ROW_MODEL.with(|model| d.set_rows(ModelRc::from(model.clone())));
    d.on_new_alarm(|| act(|s| open_form(s, None)));
    d.on_edit(|id| {
        act(move |s| {
            // The row's alarm may have just ended.
            if let Some(a) = cmd::alarms_list().iter().find(|a| a.id == id.as_str()) {
                open_form(s, Some(a));
            }
        })
    });
    d.on_switch(|id, on| job(move |_| cmd::alarm_set_off(id.into(), !on, crate::panels::meeting::zone())));
    d.on_fold(|| act(|s| s.expanded = !s.expanded));
    let weak = ui.as_weak();
    d.on_save(move || {
        let Some(ui) = weak.upgrade() else { return };
        let (name, w) = (String::from(ui.global::<AlarmData>().get_name()), words(&ui));
        act(move |s| save(s, name, &w));
    });
    d.on_cancel(|| act(close_form));
    d.on_delete(|| {
        act(|s| {
            if let Some(id) = s.draft.as_ref().and_then(|d| d.id.clone()) {
                cmd::alarm_delete(id);
            }
            close_form(s);
        })
    });
    let weak = ui.as_weak();
    d.on_name_typed(move || {
        let Some(ui) = weak.upgrade() else { return };
        let name = String::from(ui.global::<AlarmData>().get_name());
        if STATE.with_borrow(|s| s.draft.as_ref().is_some_and(|d| d.name != name)) {
            edit_draft(move |d| d.name = name);
        }
    });
    d.on_hour_step(|n| edit_draft(move |d| d.step_mins(i64::from(n) * 60)));
    d.on_minute_step(|n| edit_draft(move |d| d.step_mins(i64::from(n))));
    d.on_day_step(|n| edit_draft(move |d| d.step_day(i64::from(n))));
    d.on_toggle_day(|i| {
        edit_draft(move |d| {
            if let Some(day) = alarm_text::CIRCLES.get(i.max(0) as usize) {
                d.days = alarm_text::toggle_day(&d.days, *day);
                d.touched = true;
            }
        })
    });
    d.on_pick_repeat(|kind| {
        edit_draft(move |d| {
            d.days = match kind {
                1 => alarm_text::ALL_DAYS.to_vec(),
                2 => alarm_text::WEEKDAYS.to_vec(),
                _ => Vec::new(),
            };
            d.touched = true;
        })
    });
    d.on_from_now(|min| edit_draft(move |d| d.set_from_now(i64::from(min), Local::now())));
    d.on_stop(|by_key, repeat| {
        act(move |s| {
            let began = s.ring.as_ref().map_or_else(now_ms, |r| r.1);
            if !by_key || key_may_stop(began, now_ms(), repeat) {
                end_ring(s, false);
            }
        })
    });
    d.on_snooze(|| act(|s| end_ring(s, true)));
    d.on_tick(|| job(|_| {}));
}

/// Back and Esc on the form go to the list.
pub fn back() -> bool {
    STATE.with_borrow_mut(|s| {
        let form = view_of(s) == View::Edit;
        if form {
            close_form(s);
        }
        form
    })
}

/// The card of this id was closed or left.
pub fn answer(id: &str, _: Option<usize>) {
    STATE.with_borrow_mut(|s| s.cards.retain(|c| c.0 != id));
}

/// A ring whose panel could not open (no monitor) tries again on each ring tick; a panel that shows stays as it is.
fn reopen() {
    events::push(Ev::Open(NAME.into()));
}

pub fn closed() {
    STATE.with_borrow_mut(|s| {
        (s.expanded, s.said) = (false, None);
        if s.draft.is_some() {
            s.parked = Some(now_ms());
        }
    });
}

pub fn event(name: &str, value: &Value) {
    match name {
        "alarms" => {
            let ring = value.as_array().and_then(|l| l.iter().find(|a| a["stage"] == 3)).and_then(|a| a["id"].as_str());
            STATE.with_borrow_mut(|s| match ring {
                Some(id) if s.sounding.as_deref() != Some(id) => {
                    s.sounding = Some(id.to_owned());
                    if s.ring.as_ref().is_none_or(|r| r.0 != id) {
                        s.ring = Some((id.to_owned(), now_ms()));
                    }
                    drop_warnings(s, id);
                    alarm_sound::start_wail(reopen);
                    // Mimi shows for the ring, also from closed or from another panel.
                    events::push(Ev::Open(NAME.into()));
                }
                None if s.sounding.take().is_some() => {
                    // Ended by the 10-minute cap, not by a key here: the "missed" card follows.
                    s.ring = None;
                    alarm_sound::stop();
                    // Cards waited for the ring, also with no page open.
                    events::push(Ev::Cards);
                }
                _ => {}
            });
        }
        "alarm" => {
            let (kind, beeps) = match value["stage"].as_str() {
                Some("soon") => (Kind::Soon, 1),
                Some("near") => (Kind::Near, 2),
                // The PC slept through it: its card stays until it is closed, so that it is never lost in silence.
                Some("missed") => (Kind::Missed, 3),
                _ => return,
            };
            let a = &value["alarm"];
            let (label, at) = (a["label"].as_str().unwrap_or_default().to_owned(), a["at"].as_i64().unwrap_or_default());
            let alarm = a["id"].as_str().unwrap_or_default();
            let id = card_id(&kind, alarm, at);
            STATE.with_borrow_mut(|s| {
                if kind != Kind::Soon {
                    drop_warnings(s, alarm);
                }
                post(s, id, Notice { kind, label, at });
            });
            if !ringing() {
                alarm_sound::beep(beeps);
            }
        }
        // A save that failed while Mimi was closed (a ring ended, a held file) is said too. So are the other stores
        // of the core, which have no panel of their own to say it.
        "alarm-save" | "focus-save" | "grow-save" | "stats-save" | "spotify-save" | "todo-save" | "shelf-save" => STATE.with_borrow_mut(|s| {
            // The alarm list may be saved again before its event arrives here.
            let ok = value["ok"] != false || (name == "alarm-save" && !alarms::unsaved());
            let card = card_of(name);
            let id = format!("unsaved:{card}");
            match save_card(&mut s.failing, name, ok) {
                // The label is the card's name: it picks the words, and the card lives while one of its stores fails.
                Some(true) => post(s, id, Notice { kind: Kind::Unsaved, label: card.to_owned(), at: 0 }),
                Some(false) => drop_card(s, &id),
                None => {}
            }
        }),
        "alarm-damaged" => STATE.with_borrow_mut(|s| post(s, "damaged".to_owned(), Notice { kind: Kind::Damaged, label: String::new(), at: 0 })),
        _ => {}
    }
}

/// The card that speaks for a store. The alarms and the shelf have their own words; the others share one card.
pub fn card_of(store: &str) -> &str {
    if matches!(store, "alarm-save" | "shelf-save") { store } else { "other-save" }
}

/// What a save event does to that store's card. Some(true): show it, for a store that was not failing (also when the
/// card speaks for another one already). Some(false): its last failing store saved. None: nothing new, so that each try
/// that fails does not bring a card back.
pub fn save_card(failing: &mut Vec<String>, store: &str, ok: bool) -> Option<bool> {
    let new = !failing.iter().any(|f| f == store);
    note_save(failing, store, ok);
    if !ok {
        return new.then_some(true);
    }
    (!new && !failing.iter().any(|f| card_of(f) == card_of(store))).then_some(false)
}

/// Keeps which stores could not save; true while one of them still cannot.
pub fn note_save(failing: &mut Vec<String>, store: &str, ok: bool) -> bool {
    failing.retain(|f| f != store);
    if !ok {
        failing.push(store.to_owned());
    }
    !failing.is_empty()
}

/// One card for each warning of each alarm; a repeat that was missed twice has two.
fn card_id(kind: &Kind, alarm: &str, at: i64) -> String {
    match kind {
        Kind::Soon => format!("soon:{alarm}"),
        Kind::Near => format!("near:{alarm}"),
        _ => format!("missed:{at}:{alarm}"),
    }
}
