//! Alarm <-> Google Calendar event: the request body and the HTTP calls (create, patch, delete, find).
//! The event carries a private property `mimiAlarm` = local alarm id, so the calendar reader can skip it.
//! ponytail: no overall deadline; each request has its own timeout (15 s), a sync is at most 3 requests. Upgrade: tokio::time::timeout.

use super::api::{api_error, redact, when, ApiErr, EVENTS};
use super::Gcal;
use reqwest::Method;
use serde_json::{json, Value};
use std::time::Duration;
use tauri::{AppHandle, Manager};

const DAY_MS: i64 = 86_400_000;
const LENGTH_MS: i64 = 15 * 60_000;
/// Sunday = 0 .. Saturday = 6, as the alarm days.
const BYDAY: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];

pub struct AlarmEvent {
    pub alarm_id: String,
    pub title: String,
    /// Start of the first ring (epoch ms).
    pub start_ms: i64,
    /// Repeat days (0 = Sunday); empty = once.
    pub days: Vec<u8>,
    /// IANA zone of the page. Needed for a repeating alarm (Google wants it); a one-off may go without.
    pub tz: String,
}

/// "RRULE:FREQ=DAILY" for all 7 days, "RRULE:FREQ=WEEKLY;BYDAY=MO,WE" (Monday first) for some, none for a one-off.
pub fn rrule(days: &[u8]) -> Option<String> {
    let mut d: Vec<u8> = days.iter().copied().filter(|d| *d < 7).collect();
    d.sort_unstable();
    d.dedup();
    match d.len() {
        0 => None,
        7 => Some("RRULE:FREQ=DAILY".into()),
        _ => {
            d.sort_by_key(|x| (x + 6) % 7);
            Some(format!("RRULE:FREQ=WEEKLY;BYDAY={}", d.iter().map(|x| BYDAY[*x as usize]).collect::<Vec<_>>().join(",")))
        }
    }
}

/// Google event ids are lowercase letters a-v and digits; the alarm id ("m" + 12 hex digits) fits.
/// Generation 0 is "mimi<alarm id>"; a later one ("g1", "g2") is used when Google keeps a deleted event's id blocked.
pub fn event_id(alarm_id: &str, generation: u32) -> String {
    if generation == 0 { format!("mimi{alarm_id}") } else { format!("mimi{alarm_id}g{generation}") }
}

/// The generation of an event id that belongs to this alarm; None for any other id (never patched or deleted).
pub fn gen_of(alarm_id: &str, gid: &str) -> Option<u32> {
    let rest = gid.strip_prefix("mimi")?.strip_prefix(alarm_id)?;
    if rest.is_empty() {
        return Some(0);
    }
    let n = rest.strip_prefix('g')?;
    (!n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit())).then(|| n.parse().ok()).flatten()
}

/// An id that is safe to put in a URL path and valid for Google (a-v and digits; the alarm file can be edited by hand).
pub fn id_ok(id: &str) -> bool {
    (5..=100).contains(&id.len()) && id.bytes().all(|b| (b'a'..=b'v').contains(&b) || b.is_ascii_digit())
}

pub fn validate(ev: &AlarmEvent, now_ms: i64) -> Result<(), String> {
    if !(1..=40).contains(&ev.alarm_id.len()) || !ev.alarm_id.bytes().all(|b| (b'a'..=b'v').contains(&b) || b.is_ascii_digit()) {
        return Err("That alarm cannot go to Google Calendar.".into());
    }
    if ev.title.trim().chars().count() > 200 {
        return Err("The title needs 1 to 200 characters.".into());
    }
    if ev.days.iter().any(|d| *d >= 7) {
        return Err("The repeat days are not valid.".into());
    }
    if ev.start_ms < now_ms - DAY_MS {
        return Err("That start time is too far in the past.".into());
    }
    if ev.start_ms > now_ms + 800 * DAY_MS {
        return Err("That start time is too far away.".into());
    }
    if !ev.days.is_empty() && ev.tz.parse::<chrono_tz::Tz>().is_err() {
        return Err("Your time zone is unknown.".into());
    }
    Ok(())
}

/// The event body. A patch of a one-off clears any old repeat rule; a create (`patch` false) has no `id` yet.
pub fn body(ev: &AlarmEvent, patch: bool) -> Value {
    let tz = Some(ev.tz.as_str()).filter(|z| !z.is_empty());
    let title = Some(ev.title.trim()).filter(|t| !t.is_empty()).unwrap_or("Alarm");
    let mut b = json!({
        "summary": title,
        "start": when(ev.start_ms, tz),
        "end": when(ev.start_ms + LENGTH_MS, tz),
        "status": "confirmed",
        "reminders": { "useDefault": false, "overrides": [{ "method": "popup", "minutes": 0 }] },
        "extendedProperties": { "private": { "mimiAlarm": ev.alarm_id } },
    });
    match rrule(&ev.days) {
        Some(r) => b["recurrence"] = json!([r]),
        None if patch => b["recurrence"] = Value::Null,
        None => {}
    }
    b
}

fn ready() -> Result<(), String> {
    match super::state() {
        "on" => Ok(()),
        "expired" => Err("Google login expired. Log in again.".into()),
        _ => Err("Connect Google in Settings.".into()),
    }
}

async fn send(http: &reqwest::Client, m: Method, url: &str, tok: &str, body: Option<&Value>) -> Result<(u16, String), ApiErr> {
    let mut r = http.request(m, url).bearer_auth(tok).timeout(Duration::from_secs(15));
    if let Some(b) = body {
        r = r.json(b);
    }
    let r = r.send().await.map_err(|_| ApiErr::Other("Could not reach Google.".into()))?;
    let status = r.status().as_u16();
    Ok((status, r.text().await.unwrap_or_default()))
}

fn ok(status: u16, body: &str) -> Result<(), ApiErr> {
    if (200..300).contains(&status) { Ok(()) } else { Err(api_error(status, body)) }
}

/// One Google request with a fresh access token; a 401 refreshes once and tries again (as gcal_create does).
async fn authed<T, Fut: std::future::Future<Output = Result<T, ApiErr>>>(app: &AppHandle, f: impl Fn(reqwest::Client, String) -> Fut) -> Result<T, String> {
    let g = app.state::<Gcal>();
    let mut tok = super::token(app, &g).await?;
    for attempt in 0..2 {
        match f(g.http.clone(), tok.clone()).await {
            Ok(v) => return Ok(v),
            Err(ApiErr::Unauthorized) if attempt == 0 => {
                *g.access.lock().unwrap() = None;
                tok = super::token(app, &g).await?;
            }
            Err(ApiErr::Unauthorized) => break,
            Err(ApiErr::Other(m)) => return Err(redact(&m, &[&tok])),
        }
    }
    Err("Google refused the login. Log in again.".into())
}

/// Highest generation tried when Google keeps refusing an id (the owner deleted the event in Google).
const MAX_GEN: u32 = 4;

async fn upsert_run(http: reqwest::Client, tok: String, ev: &AlarmEvent, existing: Option<&str>) -> Result<String, ApiErr> {
    let mut next = 0;
    if let Some(id) = existing {
        let (s, b) = send(&http, Method::PATCH, &format!("{EVENTS}/{id}"), &tok, Some(&body(ev, true))).await?;
        if !matches!(s, 404 | 410) {
            ok(s, &b)?;
            return Ok(id.to_string());
        }
        next = gen_of(&ev.alarm_id, id).map_or(0, |g| g + 1); // the event is gone: make it again, under a fresh id
    }
    for g in next..=MAX_GEN {
        let id = event_id(&ev.alarm_id, g);
        let mut create = body(ev, false);
        create["id"] = json!(id);
        let (s, b) = send(&http, Method::POST, EVENTS, &tok, Some(&create)).await?;
        if s != 409 {
            ok(s, &b)?;
            return Ok(id);
        }
        // 409: this id exists (an earlier answer got lost) or is blocked by a deleted event: patch it back, or try the next id.
        let (s, b) = send(&http, Method::PATCH, &format!("{EVENTS}/{id}"), &tok, Some(&body(ev, true))).await?;
        if !matches!(s, 404 | 410) {
            ok(s, &b)?;
            return Ok(id);
        }
    }
    Err(ApiErr::Other("Google Calendar kept refusing the event.".into()))
}

/// Creates the event, or patches the one already linked. Only an id that belongs to this alarm is ever patched.
/// Returns the Google event id.
pub async fn upsert(app: &AppHandle, ev: &AlarmEvent, existing: Option<&str>) -> Result<String, String> {
    ready()?;
    validate(ev, chrono::Utc::now().timestamp_millis())?;
    let existing = existing.filter(|g| id_ok(g) && gen_of(&ev.alarm_id, g).is_some());
    authed(app, |http, tok| upsert_run(http, tok, ev, existing)).await
}

/// Deletes the event; an event that is gone already counts as done. An id that is not this alarm's own is never touched.
pub async fn delete(app: &AppHandle, alarm_id: &str, id: &str) -> Result<(), String> {
    ready()?;
    if !id_ok(id) || gen_of(alarm_id, id).is_none() {
        return Ok(());
    }
    authed(app, |http, tok| async move {
        let (s, b) = send(&http, Method::DELETE, &format!("{EVENTS}/{id}"), &tok, None).await?;
        if matches!(s, 404 | 410) { Ok(()) } else { ok(s, &b) }
    })
    .await
}

/// Test helper: the events that carry this alarm id, as title / start / repeat rule only (compiled only for the test hook alarm_gprobe).
#[cfg(any(debug_assertions, feature = "testhooks"))]
pub async fn find(app: &AppHandle, alarm_id: &str) -> Result<Vec<Value>, String> {
    ready()?;
    let mut url = url::Url::parse(EVENTS).map_err(|_| "Bad address.".to_string())?;
    url.query_pairs_mut().append_pair("privateExtendedProperty", &format!("mimiAlarm={alarm_id}")).append_pair("fields", "items(summary,start,recurrence)");
    let url = url.to_string();
    authed(app, |http, tok| {
        let url = url.clone();
        async move {
            let (s, b) = send(&http, Method::GET, &url, &tok, None).await?;
            ok(s, &b)?;
            let v: Value = serde_json::from_str(&b).map_err(|_| ApiErr::Other("Google sent an unreadable answer.".into()))?;
            Ok(v["items"].as_array().map(|a| a.iter().map(|e| json!({ "title": e["summary"], "start": e["start"]["dateTime"], "rule": e["recurrence"] })).collect()).unwrap_or_default())
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn ev(days: Vec<u8>) -> AlarmEvent {
        AlarmEvent { alarm_id: "m0a1b2c3d4e5f".into(), title: " Tea ".into(), start_ms: NOW + 3_600_000, days, tz: "Europe/Berlin".into() }
    }

    #[test]
    fn rrule_from_day_mask() {
        assert_eq!(rrule(&[]), None);
        assert_eq!(rrule(&[0, 1, 2, 3, 4, 5, 6]).as_deref(), Some("RRULE:FREQ=DAILY"));
        assert_eq!(rrule(&[1, 2, 3, 4, 5]).as_deref(), Some("RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR"));
        assert_eq!(rrule(&[0, 6, 3, 3]).as_deref(), Some("RRULE:FREQ=WEEKLY;BYDAY=WE,SA,SU")); // Monday first, no doubles
        assert_eq!(rrule(&[2, 9]).as_deref(), Some("RRULE:FREQ=WEEKLY;BYDAY=TU")); // junk days dropped
        assert_eq!(rrule(&[9]), None);
    }

    #[test]
    fn body_of_a_one_off() {
        let b = body(&ev(vec![]), false);
        assert_eq!(b["summary"], "Tea");
        assert!(b.get("id").is_none()); // the id is added by the create call
        assert_eq!(b["extendedProperties"]["private"]["mimiAlarm"], "m0a1b2c3d4e5f");
        assert_eq!(b["reminders"]["overrides"][0]["minutes"], 0);
        assert!(b.get("recurrence").is_none());
        let (s, e) = (b["start"]["dateTime"].as_str().unwrap(), b["end"]["dateTime"].as_str().unwrap());
        let (s, e) = (chrono::DateTime::parse_from_rfc3339(s).unwrap(), chrono::DateTime::parse_from_rfc3339(e).unwrap());
        assert_eq!(s.timestamp_millis(), NOW + 3_600_000);
        assert_eq!((e - s).num_minutes(), 15);
        assert_eq!(b["start"]["timeZone"], "Europe/Berlin");
    }

    #[test]
    fn body_of_a_repeat_and_of_a_patch() {
        let b = body(&ev(vec![1, 3]), false);
        assert_eq!(b["recurrence"][0], "RRULE:FREQ=WEEKLY;BYDAY=MO,WE");
        assert_eq!(b["end"]["timeZone"], "Europe/Berlin");
        let p = body(&ev(vec![1, 3]), true);
        assert!(p.get("id").is_none() && p["recurrence"][0] == "RRULE:FREQ=WEEKLY;BYDAY=MO,WE");
        assert!(body(&ev(vec![]), true)["recurrence"].is_null()); // repeat -> once clears the rule
        assert!(body(&ev(vec![]), true).as_object().unwrap().contains_key("recurrence"));
        let mut e = ev(vec![]);
        e.title = "  ".into();
        e.tz = String::new();
        let b = body(&e, false);
        assert_eq!(b["summary"], "Alarm");
        assert!(b["start"].get("timeZone").is_none() && b["start"]["dateTime"].is_string());
    }

    #[test]
    fn checks() {
        assert!(validate(&ev(vec![]), NOW).is_ok() && validate(&ev(vec![1]), NOW).is_ok());
        let bad = |f: &dyn Fn(&mut AlarmEvent)| { let mut e = ev(vec![1]); f(&mut e); validate(&e, NOW).is_err() };
        assert!(bad(&|e| e.title = "x".repeat(201)));
        assert!(!bad(&|e| e.title = "я".repeat(200)));
        assert!(bad(&|e| e.days = vec![7]));
        assert!(bad(&|e| e.tz = "Not/AZone".into())); // a repeat needs a real zone
        assert!(bad(&|e| e.tz = String::new()));
        assert!(validate(&AlarmEvent { tz: String::new(), ..ev(vec![]) }, NOW).is_ok()); // a one-off does not
        assert!(bad(&|e| e.start_ms = NOW - DAY_MS - 1));
        assert!(bad(&|e| e.start_ms = NOW + 801 * DAY_MS));
        assert!(bad(&|e| e.alarm_id = "cal:x".into()));
        assert!(bad(&|e| e.alarm_id = String::new()));
    }

    #[test]
    fn an_event_id_binds_to_its_own_alarm() {
        let a = "m0a1b2c3d4e5f";
        assert_eq!(event_id(a, 0), "mimim0a1b2c3d4e5f");
        assert_eq!(event_id(a, 2), "mimim0a1b2c3d4e5fg2");
        assert_eq!(gen_of(a, "mimim0a1b2c3d4e5f"), Some(0));
        assert_eq!(gen_of(a, "mimim0a1b2c3d4e5fg2"), Some(2));
        // a foreign id (another alarm, a meeting, hand-edited text) is never ours: no patch, no delete
        assert_eq!(gen_of(a, "mimim999999999999"), None);
        assert_eq!(gen_of(a, "mimim0a1b2c3d4e5fx"), None);
        assert_eq!(gen_of(a, "mimim0a1b2c3d4e5fg"), None);
        assert_eq!(gen_of(a, "mimim0a1b2c3d4e5fg123"), None);
        assert_eq!(gen_of(a, "bd28e2l42t2ms6g8vkgdm15p2s"), None);
        assert_eq!(gen_of(a, ""), None);
        assert_eq!(gen_of("m0a1b2c3d4e5", "mimim0a1b2c3d4e5f"), None); // a longer id of another alarm that starts the same
    }

    #[test]
    fn stored_ids_are_checked_before_a_url() {
        assert!(id_ok("mimim0a1b2c3d4e5f"));
        assert!(!id_ok("../../x") && !id_ok("ab") && !id_ok("a/b/cdef") && !id_ok("ABCDE") && !id_ok("a?b=cdef") && !id_ok("wxyz_1234"));
    }
}
