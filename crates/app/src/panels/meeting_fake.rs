//! The made-up calendar service (MIMI_CALENDAR_FAKE=<scene>, see meeting_io.rs). No network, no Credential Manager,
//! no browser, no clipboard. The meetings go into the core's own list, so the panel reads them as real ones.

use super::io::{reply, scene, send};
use crate::log::note;
use mimi_core::alarms::{self, cmd};
use mimi_core::calendar::CalEvent;
use serde_json::{Value, json};
use std::cell::RefCell;

const LONG: &str = "Quarterly planning with the design, engineering and research teams of all three offices";

pub(super) struct Service {
    pub(super) google: &'static str,
    pub(super) calendars: Vec<Value>,
}

thread_local! {
    static SERVICE: RefCell<Option<Service>> = const { RefCell::new(None) };
}

fn with<T>(f: impl FnOnce(&mut Service) -> T) -> T {
    SERVICE.with_borrow_mut(|s| f(s.get_or_insert_with(|| first(scene().unwrap_or("off"), alarms::now_ms()))))
}

fn calendar(n: usize, name: &str, provider: &str, read: i64, ok: bool) -> Value {
    json!({"id": format!("{n:012x}"), "name": name, "provider": provider, "masked": "calendar.example.com…abcd", "last_sync": read, "ok": ok})
}

pub(super) fn first(scene: &str, now: i64) -> Service {
    let google = match scene {
        "on" | "full" | "empty" | "offline" | "fail" | "soon" | "ring" | "wait" | "unread" => "on",
        "expired" => "expired",
        _ => "off",
    };
    let calendars = match scene {
        "on" | "soon" | "ring" | "unread" => vec![calendar(1, "Work", "google", now - 120_000, true)],
        "offline" => vec![calendar(1, "Work", "google", now - 7_200_000, false)],
        "error" => vec![calendar(1, "Home", "icloud", 0, false)],
        "full" => (1..=8).map(|n| calendar(n, if n == 2 { LONG } else { "Team calendar" }, ["google", "outlook", "icloud", "proton"][n % 4], now - 60_000 * n as i64, n != 3)).collect(),
        _ => vec![],
    };
    Service { google, calendars }
}

/// The meetings of a scene: (name, minutes from now, link).
pub(super) fn meetings(scene: &str) -> Vec<(&'static str, i64, &'static str)> {
    const MEET: &str = "https://meet.google.com/abc-defg-hij";
    match scene {
        "on" | "unread" => vec![("Daily standup", 18, MEET), ("Lunch with Sam", 190, ""), ("Design review", 26 * 60, "https://us02web.zoom.us/j/1234567890")],
        "offline" => vec![("Daily standup", 18, MEET)],
        "soon" => vec![("Daily standup", 1, MEET)],
        "ring" => vec![("Daily standup", 0, MEET)],
        "full" => vec![
            (LONG, 25, MEET),
            ("Look-alike link: no Join key", 55, "https://meet.google.com.evil.example/x"),
            ("Customer call", 140, "https://teams.microsoft.com/l/meetup-join/1"),
            ("Retro", 300, MEET),
            ("Планирование спринта и разбор задач всей командой", 25 * 60, MEET),
            ("Həftəlik komanda görüşü və planlaşdırma", 27 * 60, ""),
        ],
        _ => vec![],
    }
}

pub fn start(scene: &str) {
    // These two reach a ring: only in a debug build that plays no sound.
    if matches!(scene, "soon" | "ring") && !(cfg!(debug_assertions) && std::env::var_os("MIMI_TEST_MUTE").is_some()) {
        return note!("calendar fake {scene} needs a debug build with MIMI_TEST_MUTE");
    }
    let now = alarms::now_ms();
    let soon = if scene == "ring" { 3_000 } else { 10_000 };
    let events: Vec<CalEvent> = meetings(scene)
        .into_iter()
        .enumerate()
        // A new id each run: a meeting that was stopped or removed before does not hide this one.
        .map(|(i, (title, min, link))| CalEvent { id: format!("cal:fake{i}:{now}"), title: title.into(), at: now + min * 60_000 + soon, link: link.into() })
        .collect();
    if !events.is_empty() {
        alarms::set_calendar_partial(events);
    }
}

/// Takes the made-up meetings out of the alarms, a ringing one too.
pub fn clear() {
    for a in cmd::alarms_list().into_iter().filter(|a| a.id.starts_with("cal:fake")) {
        cmd::alarm_delete(a.id);
    }
}

pub fn status() -> Value {
    let scene = scene().unwrap_or("off");
    with(|s| {
        let error = match scene {
            "offline" => "Could not reach the calendar. Check the internet.",
            "error" => "Calendar not found. Check that you copied the whole link.",
            "held" => "The calendar list file is damaged.",
            "unread" => "Some meetings have a time zone or repeat rule that Mimi cannot read.",
            _ => "",
        };
        let connected = s.google != "off" || !s.calendars.is_empty() || scene == "held";
        json!({
            "connected": connected, "ok": connected && (error.is_empty() || scene == "unread") && s.google != "expired", "events": meetings(scene).len(), "error": error,
            "via": if s.google == "on" { "api" } else if s.calendars.is_empty() { "" } else { "ical" }, "ical": !s.calendars.is_empty(), "list": s.calendars,
        })
    })
}

pub fn google_state() -> String {
    with(|s| s.google.to_owned())
}

fn announce() {
    send("gcal-status", json!({"state": google_state()}));
    send("calendar", status());
}

/// "wait": the browser never answers. "fail": Google refuses.
pub fn login() {
    match scene() {
        Some("wait") => {}
        Some("fail") => reply("login", 0, Err("Google login was not allowed (access_denied).".into())),
        _ => {
            with(|s| s.google = "on");
            announce();
            reply("login", 0, Ok(Value::Null));
        }
    }
}

pub fn logout() {
    with(|s| s.google = "off");
    announce();
}

pub fn create(tag: u64, meet: bool) {
    match scene() {
        Some("wait") => {}
        Some("fail") => reply("create", tag, Err("Google Calendar refused the event (403 rateLimitExceeded).".into())),
        _ => reply("create", tag, Ok(json!({"link": "https://calendar.google.com/calendar/event?eid=fake", "meet": meet.then_some("https://meet.google.com/abc-defg-hij")}))),
    }
}

pub fn gsync() {
    reply("gsync", 0, if scene() == Some("fail") { Err("Could not reach Google.".into()) } else { Ok(Value::Null) });
}

/// "found": a link of the service appears on the made-up clipboard.
pub fn watch(provider: &str) {
    if scene() == Some("found") && provider != "other" {
        send("calink-found", json!({"provider": provider, "masked": "calendar.example.com…abcd"}));
    }
}

pub fn connect(tag: u64) {
    match scene() {
        Some("wait") => {}
        Some("fail") => reply("connect", tag, Err("This link is not a calendar.".into())),
        _ => {
            let now = alarms::now_ms();
            with(|s| {
                let n = s.calendars.len() + 1;
                s.calendars.push(calendar(n, "Calendar", "other", now, true));
            });
            send("calendar", status());
            reply("connect", tag, Ok(json!({"name": "Calendar", "provider": "other", "count": 3, "next_title": "Daily standup", "next_at": now + 3_600_000, "cleared": true})));
        }
    }
}

pub fn remove(id: &str) {
    with(|s| s.calendars.retain(|c| c["id"] != id));
    send("calendar", status());
    reply("remove", 0, Ok(Value::Null));
}
