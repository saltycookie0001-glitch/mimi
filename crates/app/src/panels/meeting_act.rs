//! What the owner and the core do to the meeting panel: the callbacks of MeetingData, the events and the answers of
//! the service.

use super::rules::{self, LENGTHS, PROVIDERS, TITLE_MAX};
use super::words::W;
use super::{Link, Msg, STATE, State, Switch, View, io, open, post, say, stop_link, write_pref};
use crate::events::{self, Ev};
use crate::notice;
use crate::panels::job;
use crate::{MeetingData, PanelWindow};
use mimi_core::alarms::Alarm;
use mimi_core::gcal::api::{NewEvent, new_event_id};
use serde_json::Value;
use slint::{ComponentHandle, Timer};
use std::time::{Duration, Instant};
use windows::Win32::Globalization::{U_ZERO_ERROR, ucal_getDefaultTimeZone};

/// Runs `work` on the state, on the UI thread; the panel is filled again after it.
fn act(work: impl FnOnce(&mut State) + 'static) {
    job(move |_| STATE.with_borrow_mut(work));
}

/// The PC's IANA time zone ("Europe/Berlin"): Google needs it for a repeating event.
pub fn zone() -> Option<String> {
    let mut buf = [0u16; 64];
    let mut status = U_ZERO_ERROR;
    // SAFETY: the buffer and its length belong together; ICU writes at most that many.
    let n = unsafe { ucal_getDefaultTimeZone(buf.as_mut_ptr(), buf.len() as i32, &mut status) };
    let n = usize::try_from(n).ok().filter(|n| status.0 <= 0 && (1..buf.len()).contains(n))?;
    Some(String::from_utf16_lossy(&buf[..n])).filter(|z| z != "Etc/Unknown")
}

/// Takes away a short line after `ms`.
fn later(ms: u64, work: impl FnOnce(&mut State) + 'static) {
    Timer::single_shot(Duration::from_millis(ms), move || act(work));
}

/// An edit of the new event: the "saved" block goes, so that the next Save makes the next event.
fn edit(work: impl FnOnce(&mut State) + 'static) {
    act(|s| {
        if !s.saving {
            (s.result, s.copied, s.msg) = (None, None, None);
            work(s);
        }
    });
}

/// The event that Save sends. No guests: it has no attendee field, so Google sends no invitation.
pub(super) fn draft(s: &mut State, name: String) -> NewEvent {
    let (when, base) = s.when();
    if s.event_id.is_none() {
        s.event_id = new_event_id().ok(); // without one the core makes its own
    }
    NewEvent { title: name, start_ms: when.start_ms(base), minutes: s.length, meet: s.meet, description: None, tz: zone(), id: s.event_id.clone() }
}

pub(super) fn save(s: &mut State, title: String) {
    s.title = title;
    if s.saving || s.result.is_some() {
        return;
    }
    let name: String = s.title.trim().chars().take(TITLE_MAX).collect();
    if name.is_empty() {
        s.msg = Some((Msg::Word(W::GcNeedTitle), true));
        return;
    }
    if s.google != "on" {
        (s.view, s.from_form, s.setup_msg) = (View::Setup, true, Some((Msg::Word(W::GcNeedLogin), false)));
        return;
    }
    (s.saving, s.msg) = (true, None);
    let event = draft(s, name);
    io::create(s.form, event);
}

/// Sends a typed or pasted link to the core; the field was emptied already.
pub(super) fn paste(s: &mut State, text: String) {
    s.typed = 0;
    if text.trim().is_empty() || s.view != View::Steps || s.link == Link::Busy {
        return;
    }
    match io::link_paste(text) {
        Ok(masked) => (s.link, s.masked, s.paused, s.pasted, s.no_watch) = (Link::Found, masked, false, true, false),
        Err(e) => (s.link, s.masked) = (Link::Failed(Msg::Core(e)), String::new()),
    }
}

/// "Not this". A pasted link had stopped the watcher already, so the line must not say that it watches.
pub(super) fn reject(s: &mut State) {
    io::link_reject();
    (s.link, s.masked) = (Link::Wait, String::new());
    s.no_watch = std::mem::take(&mut s.pasted) && PROVIDERS[s.provider].0 != "other";
}

fn pick(s: &mut State, i: usize) {
    stop_link(s);
    (s.view, s.provider, s.since) = (View::Steps, i.min(PROVIDERS.len() - 1), Some(Instant::now()));
    if let Err(e) = io::link_start(PROVIDERS[s.provider].0) {
        s.link = Link::Failed(Msg::Core(e));
    }
}

/// The Connect or Done key of the link steps.
fn yes(s: &mut State) {
    if matches!(s.link, Link::Done(_)) {
        stop_link(s);
        s.view = View::Pick;
        if !super::leave(s) {
            events::push(Ev::Back);
        }
        return;
    }
    if !(s.link == Link::Found || matches!(s.link, Link::Failed(_)) && !s.masked.is_empty()) {
        return;
    }
    s.link = Link::Busy;
    s.attempt += 1;
    let tag = s.attempt;
    io::link_connect(tag);
    // Never wait for ever.
    later(30_000, move |s| {
        if s.attempt == tag && s.link == Link::Busy {
            s.link = Link::Failed(Msg::Core("The calendar did not answer.".into()));
        }
    });
}

/// The Google account key of Settings.
fn google_row(s: &mut State) {
    match s.google.as_str() {
        "on" => io::logout(),
        "expired" if !s.setup_busy => {
            (s.setup_busy, s.google_msg) = (true, Some(Msg::Word(W::SetFinishBrowser)));
            io::login(None, None);
        }
        "expired" => {}
        _ => {
            (s.view, s.ret, s.from_form, s.setup_msg) = (View::Setup, Some("settings"), false, None);
            open(super::NAME);
        }
    }
}

pub(super) fn wire(ui: &PanelWindow) {
    let d = ui.global::<MeetingData>();
    d.on_show_list(|| act(|s| (s.view, s.list_msg) = (View::List, None)));
    d.on_step(|unit, dir| edit(move |s| s.when = Some(s.when().0.bump(unit, i64::from(dir)))));
    d.on_pick_length(|i| edit(move |s| s.length = LENGTHS[(i.max(0) as usize).min(LENGTHS.len() - 1)]));
    d.on_set_meet(|on| {
        edit(move |s| {
            s.meet = on;
            if !write_pref(&s.dir, "gcal_meet", on) {
                s.msg = Some((Msg::Word(W::PrefFailed), true));
            }
        })
    });
    let weak = ui.as_weak();
    d.on_save(move || {
        let Some(ui) = weak.upgrade() else { return };
        let title = String::from(ui.global::<MeetingData>().get_title());
        act(move |s| save(s, title));
    });
    // No refill here: it runs at each key.
    d.on_title_typed(|text| {
        STATE.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.title = text.into();
            }
        })
    });
    d.on_new_event(|| edit(|s| (s.title, s.named, s.when, s.length, s.event_id) = (String::new(), false, None, 30, None)));
    d.on_open_event(|| {
        act(|s| {
            if let Some((link, _)) = &s.result {
                io::open_event(link.clone());
            }
        })
    });
    d.on_copy_meet(|| {
        act(|s| {
            let Some(meet) = s.result.as_ref().and_then(|r| r.1.clone()) else { return };
            s.copied = Some(Msg::Word(if io::copy(meet).is_ok() { W::AskCopied } else { W::AskCopyFailed }));
            later(1600, |s| s.copied = None);
        })
    });
    d.on_join(|id| {
        act(move |s| {
            s.list_msg = Some(match io::join(io::From::List, id.into()) {
                Ok(()) => Msg::Word(W::JoinOpening),
                Err(e) => Msg::Core(e),
            });
            later(3500, |s| s.list_msg = None);
        })
    });
    d.on_tick(|| job(|_| {}));
    d.on_open_setup_page(|step| act(move |_| io::open_setup_page(step.clamp(1, 3) as u8)));
    let weak = ui.as_weak();
    d.on_google_connect(move || {
        let Some(ui) = weak.upgrade() else { return };
        let d = ui.global::<MeetingData>();
        let (id, secret) = (d.get_client_id().trim().to_owned(), d.get_client_secret().trim().to_owned());
        let expired = d.get_expired();
        if !expired && (id.is_empty() || secret.is_empty()) {
            return act(|s| s.setup_msg = Some((Msg::Word(W::GcNeedFields), true)));
        }
        if d.get_setup_busy() {
            return;
        }
        d.set_setup_busy(true);
        // The secret leaves the field as soon as it is sent.
        d.set_client_secret("".into());
        act(move |s| {
            if !s.setup_busy {
                (s.setup_busy, s.setup_msg) = (true, Some((Msg::Word(W::GcContinue), false)));
                io::login(Some(id).filter(|v| !v.is_empty()), Some(secret).filter(|v| !v.is_empty()));
            }
        })
    });
    d.on_pick_provider(|i| act(move |s| pick(s, i.max(0) as usize)));
    d.on_open_provider(|| act(|s| io::open_provider(PROVIDERS[s.provider].0)));
    let weak = ui.as_weak();
    d.on_paste(move || {
        let Some(ui) = weak.upgrade() else { return };
        let d = ui.global::<MeetingData>();
        let text = String::from(d.get_link_text());
        d.set_link_text("".into());
        act(move |s| paste(s, text));
    });
    let weak = ui.as_weak();
    d.on_link_typed(move || {
        let Some(ui) = weak.upgrade() else { return };
        let d = ui.global::<MeetingData>();
        let text = String::from(d.get_link_text());
        let before = STATE.with_borrow_mut(|s| std::mem::replace(&mut s.typed, text.len()));
        if rules::looks_pasted(before, &text) {
            d.set_link_text("".into());
            act(move |s| paste(s, text));
        }
    });
    d.on_link_yes(|| act(yes));
    d.on_link_no(|| act(reject));
    // No refill here: it runs at each key. Never the secret.
    d.on_id_typed(|text| {
        STATE.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.client_id = text.into();
            }
        })
    });
    d.on_google_forget(|| act(|_| io::logout()));
    d.on_look_again(|| {
        act(|s| {
            if s.paused {
                let i = s.provider;
                pick(s, i);
            }
        })
    });
    d.on_connect_link(|from| {
        // "list": the empty list of this panel asks; Back and Done return there.
        let from = match from.as_str() {
            "alarm" => "alarm",
            "list" => "list",
            _ => "settings",
        };
        act(move |s| {
            (s.view, s.ret) = (View::Pick, Some(from));
            if from != "list" {
                open(super::NAME);
            }
        })
    });
    d.on_remove(|id| {
        act(move |s| {
            s.cal_msg = None;
            io::remove(id.into());
        })
    });
    d.on_google_row(|| act(google_row));
    d.on_alarm_gc(|on| act(move |s| s.switch.chosen = Some(on)));
    d.on_join_ring(|| {
        job(|_| {
            let Some(a) = mimi_core::alarms::cmd::alarms_list().into_iter().find(|a| a.stage == 3) else { return };
            // Like Stop, but only when the browser got the link: a failed Join keeps ringing (see `opened`).
            let id = a.id.clone();
            if !STATE.with_borrow_mut(|s| begin_ring_join(s, &id)) {
                return;
            }
            if let Err(e) = io::join(io::From::Ring, a.id) {
                STATE.with_borrow_mut(|s| (s.ring_opening, s.join_failed) = (None, Some((id, Msg::Core(e)))));
            }
        })
    });
}

/// False: Join of this ring is opening already, so a second press must not open the link again.
pub(super) fn begin_ring_join(s: &mut State, id: &str) -> bool {
    let fresh = s.ring_opening.as_deref() != Some(id);
    if fresh {
        s.ring_opening = Some(id.to_owned());
    }
    fresh
}

/// The browser answered a key that opens something (meeting_io::opened).
fn opened(value: &Value) {
    let Some(from) = io::From::ALL.into_iter().find(|f| value["tag"] == *f as u64) else { return };
    let id = value["id"].as_str().unwrap_or_default().to_owned();
    let error = value["err"].as_str().map(|e| Msg::Core(e.to_owned()));
    if from == io::From::Ring {
        STATE.with_borrow_mut(|s| s.ring_opening = None);
    }
    if from == io::From::Ring && error.is_none() {
        // The owner may have pressed Stop or Snooze while the browser opened: that alarm is left as it is (a second
        // "done" would skip the next time of a repeating one).
        if !mimi_core::alarms::cmd::alarms_list().iter().any(|a| a.id == id && a.stage == 3) {
            return STATE.with_borrow_mut(|s| s.join_failed = None);
        }
        // Outside the state: silencing the ring comes back to this panel.
        crate::panels::alarm::silence_ring(id);
        STATE.with_borrow_mut(|s| {
            s.join_failed = None;
            say(s, Msg::Word(W::JoinOpening), String::new());
        });
        return events::push(Ev::Open(notice::HOST.into()));
    }
    let Some(e) = error else { return };
    STATE.with_borrow_mut(|s| match from {
        io::From::Event => s.copied = Some(e),
        io::From::Setup => s.setup_msg = Some((e, true)),
        io::From::Provider => s.link = Link::Failed(e),
        io::From::List => s.list_msg = Some(e),
        io::From::Card => say(s, e, String::new()),
        io::From::Ring => s.join_failed = Some((id, e)),
    });
}

pub(super) fn event(name: &str, value: &Value) {
    match name {
        "calendar" => STATE.with_borrow_mut(|s| s.status = value.clone()),
        "gcal-status" => STATE.with_borrow_mut(|s| {
            s.google = value["state"].as_str().unwrap_or("off").to_owned();
            s.google_msg = None;
        }),
        // One minute before a meeting with a link.
        "alarm" if value["stage"] == "join" => {
            let a = &value["alarm"];
            let (Some(id), Some(link)) = (a["id"].as_str(), a["link"].as_str()) else { return };
            if mimi_core::meeting::allowed(link) {
                let label = a["label"].as_str().unwrap_or_default().to_owned();
                STATE.with_borrow_mut(|s| post(s, format!("join:{id}"), Msg::Word(W::JoinSoon), label));
            }
        }
        // It can arrive after the watch was stopped.
        "calink-found" => STATE.with_borrow_mut(|s| {
            if s.view == View::Steps && !matches!(s.link, Link::Busy | Link::Done(_)) {
                (s.link, s.masked, s.paused) = (Link::Found, value["masked"].as_str().unwrap_or_default().to_owned(), false);
            }
        }),
        "calink-paused" => STATE.with_borrow_mut(|s| {
            if s.view == View::Steps && !matches!(s.link, Link::Busy | Link::Done(_)) {
                (s.link, s.paused) = (Link::Wait, true);
            }
        }),
        "meeting-reply" if value["op"] == "open" => opened(value),
        "meeting-reply" => STATE.with_borrow_mut(|s| reply(s, value)),
        _ => {}
    }
}

/// An answer of the service (meeting_io::reply).
pub(super) fn reply(s: &mut State, value: &Value) {
    let tag = value["tag"].as_u64().unwrap_or(0);
    let error = value["err"].as_str().map(str::to_owned);
    let data = &value["data"];
    match value["op"].as_str().unwrap_or_default() {
        "login" => {
            s.setup_busy = false;
            let from_row = s.google_msg.take() == Some(Msg::Word(W::SetFinishBrowser));
            match error {
                Some(e) => {
                    s.setup_msg = Some((Msg::Core(e.clone()), true));
                    if from_row {
                        s.google_msg = Some(Msg::Core(e));
                        later(4000, |s| s.google_msg = None);
                    }
                }
                None => {
                    (s.setup_msg, s.client_id) = (None, String::new());
                    if s.view == View::Setup {
                        if s.from_form {
                            s.view = View::Form;
                        } else if let Some(name) = s.ret {
                            open(name);
                        }
                    }
                }
            }
        }
        "create" => {
            s.saving = false;
            // The form that asked may be closed: the answer must not get lost, or the owner makes the event again.
            if tag != s.form {
                match error {
                    Some(e) => say(s, Msg::Core(e), String::new()),
                    None => {
                        // The kept form is this event: a second Save must not make it again.
                        s.drop_draft();
                        say(s, Msg::Word(W::GcSaved), String::new());
                    }
                }
                return;
            }
            match error {
                Some(e) => s.msg = Some((Msg::Core(e), true)),
                None => {
                    s.event_id = None;
                    s.result = Some((data["link"].as_str().unwrap_or_default().to_owned(), data["meet"].as_str().map(str::to_owned)));
                }
            }
        }
        "connect" if tag == s.attempt && s.view == View::Steps => {
            s.link = match error {
                Some(e) => Link::Failed(Msg::Core(e)),
                None => Link::Done(data.clone()),
            };
        }
        "logout" => {
            if let Some(e) = error {
                s.google_msg = Some(Msg::Core(e));
                later(4000, |s| s.google_msg = None);
            }
        }
        "remove" => {
            if let Some(e) = error {
                s.cal_msg = Some(Msg::Core(e));
                later(4000, |s| s.cal_msg = None);
            }
        }
        // The alarm is saved; only a failure at Google is said.
        "gsync" => {
            if let Some(e) = error {
                say(s, Msg::Word(W::AlarmGcalFail), e);
            }
        }
        _ => {}
    }
}

/// The alarm form opened (None: a new alarm).
pub fn form_opened(alarm: Option<&Alarm>) {
    STATE.with_borrow_mut(|s| s.switch = Switch { saved: alarm.map(|a| a.gcal), chosen: None });
}

/// The alarm form saved `a`: keeps the switch's choice and asks Google in the background.
pub fn alarm_saved(a: &Alarm) {
    STATE.with_borrow_mut(|s| {
        let (checked, enabled) = rules::gc_view(&s.google, s.switch.saved, s.alarm_last, s.switch.chosen);
        let linked = a.gcal || a.gcal_id.is_some();
        if enabled {
            s.alarm_last = checked;
            if !write_pref(&s.dir, "gcal_alarm", checked) {
                say(s, Msg::Word(W::PrefFailed), String::new());
            }
        } else if linked {
            // Linked, but no login: the event stays as it was.
            let why = if s.google == "expired" { "Google login expired. Log in again." } else { "Connect Google in Settings." };
            say(s, Msg::Word(W::AlarmGcalFail), why.to_owned());
        }
        if rules::needs_sync(enabled, checked, linked) {
            io::gsync(a.id.clone(), checked, zone());
        }
    });
}
