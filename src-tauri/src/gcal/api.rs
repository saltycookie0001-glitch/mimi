//! Google Calendar events API: input checks, the request body and the answer. Pure functions where possible (tests below).

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub(super) const EVENTS: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
const DAY_MS: i64 = 86_400_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewEvent {
    pub title: String,
    /// Start as epoch milliseconds (the page builds it from the owner's local day and time).
    pub start_ms: i64,
    pub minutes: u32,
    #[serde(default)]
    pub meet: bool,
    #[serde(default)]
    pub description: Option<String>,
    /// IANA zone of the page ("Europe/Berlin"). Unknown or missing: the start carries a plain offset.
    #[serde(default)]
    pub tz: Option<String>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Created {
    pub link: String,
    pub meet: Option<String>,
}

pub enum ApiErr {
    /// The access token was refused (expired early or revoked): the caller refreshes once and retries.
    Unauthorized,
    Other(String),
}

/// Input checks at the boundary (the page is not trusted).
pub fn validate(ev: &NewEvent, now_ms: i64) -> Result<(), String> {
    let n = ev.title.trim().chars().count();
    if !(1..=200).contains(&n) {
        return Err("The title needs 1 to 200 characters.".into());
    }
    if !(5..=480).contains(&ev.minutes) {
        return Err("The length must be 5 to 480 minutes.".into());
    }
    if ev.start_ms < now_ms - DAY_MS {
        return Err("That start time is too far in the past.".into());
    }
    if ev.start_ms > now_ms + 800 * DAY_MS {
        return Err("That start time is too far away.".into());
    }
    if ev.description.as_deref().is_some_and(|d| d.chars().count() > 2000) {
        return Err("The description is too long (2000 characters at most).".into());
    }
    Ok(())
}

/// `dateTime` with an offset always; `timeZone` only for a valid IANA name.
pub(super) fn when(ms: i64, tz: Option<&str>) -> Value {
    let utc: DateTime<Utc> = DateTime::from_timestamp_millis(ms).unwrap_or_default();
    match tz.and_then(|z| z.parse::<chrono_tz::Tz>().ok()) {
        Some(z) => json!({ "dateTime": utc.with_timezone(&z).to_rfc3339_opts(SecondsFormat::Secs, false), "timeZone": z.name() }),
        None => json!({ "dateTime": utc.with_timezone(&chrono::Local).to_rfc3339_opts(SecondsFormat::Secs, false) }),
    }
}

pub fn event_body(ev: &NewEvent, request_id: &str) -> Value {
    let end_ms = (DateTime::from_timestamp_millis(ev.start_ms).unwrap_or_default() + Duration::minutes(i64::from(ev.minutes))).timestamp_millis();
    let tz = ev.tz.as_deref();
    let mut body = json!({ "summary": ev.title.trim(), "start": when(ev.start_ms, tz), "end": when(end_ms, tz) });
    if let Some(d) = ev.description.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        body["description"] = json!(d);
    }
    if ev.meet {
        body["conferenceData"] = json!({ "createRequest": { "requestId": request_id, "conferenceSolutionKey": { "type": "hangoutsMeet" } } });
    }
    body
}

/// The Meet link of an event answer. ponytail: Google can answer with the Meet request still "pending"
/// (no link yet); Mimi does not poll for it. Upgrade path: GET the event once more after a second.
pub fn parse_created(v: &Value) -> Result<Created, String> {
    let link = v["htmlLink"].as_str().filter(|l| link_ok(l)).ok_or("Google sent no event link.")?;
    let meet = v["hangoutLink"]
        .as_str()
        .or_else(|| v["conferenceData"]["entryPoints"].as_array()?.iter().find(|e| e["entryPointType"] == "video")?.get("uri")?.as_str())
        .filter(|m| m.starts_with("https://meet.google.com/") && m.len() < 100);
    Ok(Created { link: link.to_string(), meet: meet.map(str::to_string) })
}

/// Only Google's own calendar pages may be opened in the browser.
pub fn link_ok(s: &str) -> bool {
    url::Url::parse(s).is_ok_and(|u| u.scheme() == "https" && match u.host_str() {
        Some("calendar.google.com") => true,
        Some("www.google.com") => u.path().starts_with("/calendar"),
        _ => false,
    })
}

/// Hides every secret in a message and cuts it short. Applied to each error that leaves Rust.
pub fn redact(msg: &str, secrets: &[&str]) -> String {
    let mut s = msg.to_string();
    for x in secrets.iter().filter(|x| x.len() >= 4) {
        s = s.replace(x, "***");
    }
    s.chars().take(200).collect()
}

fn word(v: &Value) -> String {
    v.as_str().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect()
}

/// A short fixed-form error from Google's error body: only the status number and the reason word, never the body text.
pub fn api_error(status: u16, body: &str) -> ApiErr {
    if status == 401 {
        return ApiErr::Unauthorized;
    }
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let reason = word(&v["error"]["errors"][0]["reason"]);
    let reason = if reason.is_empty() { word(&v["error"]["status"]) } else { reason };
    ApiErr::Other(match reason.as_str() {
        "accessNotConfigured" => "Turn on the Google Calendar API in your Google Cloud project.".to_string(),
        "" => format!("Google Calendar refused the event ({status})."),
        r => format!("Google Calendar refused the event ({status} {r})."),
    })
}

pub async fn create(http: &reqwest::Client, token: &str, ev: &NewEvent, request_id: &str) -> Result<Created, ApiErr> {
    let url = if ev.meet { format!("{EVENTS}?conferenceDataVersion=1") } else { EVENTS.to_string() };
    let r = http.post(url).bearer_auth(token).json(&event_body(ev, request_id)).send().await.map_err(|_| ApiErr::Other("Could not reach Google.".into()))?;
    let status = r.status().as_u16();
    let body = r.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(api_error(status, &body));
    }
    let v: Value = serde_json::from_str(&body).map_err(|_| ApiErr::Other("Google sent an unreadable answer.".into()))?;
    parse_created(&v).map_err(ApiErr::Other)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn ev() -> NewEvent {
        NewEvent { title: " Standup ".into(), start_ms: NOW + 3_600_000, minutes: 30, meet: false, description: None, tz: Some("Europe/Berlin".into()) }
    }

    #[test]
    fn body_without_meet() {
        let b = event_body(&ev(), "rid");
        assert_eq!(b["summary"], "Standup");
        assert_eq!(b["start"]["timeZone"], "Europe/Berlin");
        assert!(b["start"]["dateTime"].as_str().unwrap().ends_with("+01:00") || b["start"]["dateTime"].as_str().unwrap().ends_with("+02:00"));
        assert!(b.get("conferenceData").is_none() && b.get("description").is_none());
    }

    #[test]
    fn body_with_meet_and_description() {
        let mut e = ev();
        e.meet = true;
        e.description = Some("  Agenda ".into());
        let b = event_body(&e, "rid-1");
        assert_eq!(b["conferenceData"]["createRequest"]["requestId"], "rid-1");
        assert_eq!(b["conferenceData"]["createRequest"]["conferenceSolutionKey"]["type"], "hangoutsMeet");
        assert_eq!(b["description"], "Agenda");
    }

    #[test]
    fn end_is_start_plus_length_and_zone_is_checked() {
        let mut e = ev();
        e.tz = Some("Not/AZone".into());
        e.start_ms = 1_800_003_600_000; // 2027-01-15T08:20:00Z
        let b = event_body(&e, "r");
        assert!(b["start"].get("timeZone").is_none()); // no valid IANA name: only the offset
        let (s, f) = (b["start"]["dateTime"].as_str().unwrap(), b["end"]["dateTime"].as_str().unwrap());
        let (s, f) = (DateTime::parse_from_rfc3339(s).unwrap(), DateTime::parse_from_rfc3339(f).unwrap());
        assert_eq!(s.timestamp_millis(), e.start_ms);
        assert_eq!((f - s).num_minutes(), 30);
    }

    #[test]
    fn checks() {
        assert!(validate(&ev(), NOW).is_ok());
        let bad = |f: &dyn Fn(&mut NewEvent)| { let mut e = ev(); f(&mut e); validate(&e, NOW).is_err() };
        assert!(bad(&|e| e.title = "  ".into()));
        assert!(bad(&|e| e.title = "x".repeat(201)));
        assert!(!bad(&|e| e.title = "я".repeat(200))); // chars, not bytes
        assert!(bad(&|e| e.minutes = 4));
        assert!(bad(&|e| e.minutes = 481));
        assert!(!bad(&|e| e.minutes = 5));
        assert!(!bad(&|e| e.minutes = 480));
        assert!(bad(&|e| e.start_ms = NOW - DAY_MS - 1));
        assert!(!bad(&|e| e.start_ms = NOW - DAY_MS));
        assert!(bad(&|e| e.start_ms = NOW + 900 * DAY_MS));
        assert!(bad(&|e| e.description = Some("d".repeat(2001))));
    }

    #[test]
    fn answer_and_links() {
        let v = json!({ "htmlLink": "https://www.google.com/calendar/event?eid=abc", "hangoutLink": "https://meet.google.com/abc-defg-hij" });
        assert_eq!(parse_created(&v).unwrap(), Created { link: "https://www.google.com/calendar/event?eid=abc".into(), meet: Some("https://meet.google.com/abc-defg-hij".into()) });
        let v = json!({ "htmlLink": "https://calendar.google.com/x", "conferenceData": { "entryPoints": [{ "entryPointType": "video", "uri": "https://meet.google.com/zzz" }] } });
        assert_eq!(parse_created(&v).unwrap().meet.as_deref(), Some("https://meet.google.com/zzz"));
        let pending = json!({ "htmlLink": "https://www.google.com/calendar/event?eid=abc" });
        assert_eq!(parse_created(&pending).unwrap().meet, None);
        assert!(parse_created(&json!({ "htmlLink": "https://evil.example/x" })).is_err());
        assert!(!link_ok("https://www.google.com/search?q=x") && !link_ok("http://www.google.com/x") && !link_ok("https://www.google.com.evil.io/x") && !link_ok("javascript:alert(1)"));
    }

    #[test]
    fn errors_hide_secrets_and_bodies() {
        assert_eq!(redact("bad GOCSPX-secret123 and ya29.token ok", &["GOCSPX-secret123", "ya29.token"]), "bad *** and *** ok");
        assert_eq!(redact(&"x".repeat(500), &[]).len(), 200);
        // The body text (which could echo a token) never reaches the message.
        let ApiErr::Other(m) = api_error(403, r#"{"error":{"message":"token ya29.SECRET bad","errors":[{"reason":"rateLimitExceeded"}]}}"#) else { panic!() };
        assert_eq!(m, "Google Calendar refused the event (403 rateLimitExceeded).");
        assert!(!m.contains("ya29"));
        let ApiErr::Other(m) = api_error(403, r#"{"error":{"errors":[{"reason":"accessNotConfigured"}]}}"#) else { panic!() };
        assert!(m.contains("Calendar API"));
        assert!(matches!(api_error(401, "{}"), ApiErr::Unauthorized));
        let ApiErr::Other(m) = api_error(500, "<html>") else { panic!() };
        assert_eq!(m, "Google Calendar refused the event (500).");
    }
}
