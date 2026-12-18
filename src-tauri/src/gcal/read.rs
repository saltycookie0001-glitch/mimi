//! Reads the next meetings of the main calendar through the Google login (phase 2). Gives the same
//! `CalEvent` list as the iCal reader, so alarms, warnings and Join work unchanged.
//! ponytail: main calendar only (`primary`), one page of at most 50 events, no paging. Upgrade: calendarList + nextPageToken.

use super::api::{api_error, ApiErr, EVENTS};
use crate::calendar::CalEvent;
use serde_json::Value;

const MAX_EVENTS: usize = 50;
const MAX_BODY: usize = 1_000_000;
const HOUR_MS: i64 = 3_600_000;
/// Same window as the iCal reader: 1 hour back, 2 days ahead.
const AHEAD_MS: i64 = 2 * 86_400_000;
const FIELDS: &str = "items(id,recurringEventId,summary,start,end,status,hangoutLink,location,conferenceData/entryPoints,attendees(self,responseStatus),extendedProperties/private)";

fn rfc3339(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Turns Google's answer into meetings. All-day events (a date, no time) get no alarm, like in the iCal reader.
pub fn parse(v: &Value, now_ms: i64) -> Vec<CalEvent> {
    let (from, to) = (now_ms - HOUR_MS, now_ms + AHEAD_MS);
    let mut out = vec![];
    for e in v["items"].as_array().map(Vec::as_slice).unwrap_or_default().iter().take(MAX_EVENTS) {
        let declined = e["attendees"].as_array().is_some_and(|a| a.iter().any(|x| x["self"] == true && x["responseStatus"] == "declined"));
        // An event Mimi made from one of its own alarms: the alarm itself rings, so no second (calendar) alarm.
        if e["status"] == "cancelled" || declined || e["extendedProperties"]["private"]["mimiAlarm"].is_string() {
            continue;
        }
        let Some(at) = e["start"]["dateTime"].as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|d| d.timestamp_millis()) else { continue };
        // One id per occurrence for both sources: the series id (iCal UID without "@google.com") and the start minute.
        let id: String = e["recurringEventId"].as_str().or(e["id"].as_str()).unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')).take(100).collect();
        if id.is_empty() || at < from || at > to {
            continue;
        }
        let title = match e["summary"].as_str().map(str::trim) {
            Some(s) if !s.is_empty() => s.chars().take(80).collect(),
            _ => "Meeting".to_string(),
        };
        let video = e["conferenceData"]["entryPoints"].as_array().and_then(|a| a.iter().find(|p| p["entryPointType"] == "video")).and_then(|p| p["uri"].as_str());
        let owned: Vec<String> = [e["hangoutLink"].as_str(), video, e["location"].as_str()].into_iter().flatten().map(|s| s.chars().take(500).collect()).collect();
        let texts: Vec<&str> = owned.iter().map(String::as_str).collect();
        let link = crate::meeting::find_meeting_link(&texts).unwrap_or_default();
        out.push(CalEvent { id: format!("cal:{id}:{}", at / 60_000), title, at, link });
    }
    out
}

pub async fn list(http: &reqwest::Client, token: &str, now_ms: i64) -> Result<Vec<CalEvent>, ApiErr> {
    let q = [
        ("timeMin", rfc3339(now_ms - HOUR_MS)),
        ("timeMax", rfc3339(now_ms + AHEAD_MS)),
        ("singleEvents", "true".into()),
        ("orderBy", "startTime".into()),
        ("eventTypes", "default".into()),
        ("maxResults", MAX_EVENTS.to_string()),
        ("fields", FIELDS.into()),
    ];
    let mut url = url::Url::parse(EVENTS).map_err(|_| ApiErr::Other("Bad address.".into()))?;
    url.query_pairs_mut().extend_pairs(q.iter().map(|(k, v)| (*k, v.as_str())));
    let r = http.get(url).bearer_auth(token).send().await.map_err(|_| ApiErr::Other("Could not reach Google.".into()))?;
    let status = r.status().as_u16();
    if r.content_length().is_some_and(|n| n > MAX_BODY as u64) {
        return Err(ApiErr::Other("Google sent too much data.".into()));
    }
    let mut r = r;
    let mut bytes = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|_| ApiErr::Other("Could not reach Google.".into()))? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX_BODY {
            return Err(ApiErr::Other("Google sent too much data.".into()));
        }
    }
    let body = String::from_utf8_lossy(&bytes).into_owned();
    if !(200..300).contains(&status) {
        return Err(match api_error(status, &body) {
            ApiErr::Other(m) => ApiErr::Other(m.replace("refused the event", "refused the calendar read")),
            e => e,
        });
    }
    let v: Value = serde_json::from_str(&body).map_err(|_| ApiErr::Other("Google sent an unreadable answer.".into()))?;
    Ok(parse(&v, now_ms))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: i64 = 1_800_000_000_000;

    fn at(offset_ms: i64) -> Value {
        json!({ "dateTime": rfc3339(NOW + offset_ms) })
    }

    #[test]
    fn timed_event_with_hangout_link() {
        let v = json!({ "items": [{ "id": "abc_1", "summary": "  Standup ", "start": at(600_000), "end": at(1_200_000), "status": "confirmed", "hangoutLink": "https://meet.google.com/abc-defg-hij" }] });
        let ev = parse(&v, NOW);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].title, "Standup");
        assert_eq!(ev[0].at, NOW + 600_000);
        assert_eq!(ev[0].link, "https://meet.google.com/abc-defg-hij");
        assert_eq!(ev[0].id, format!("cal:abc_1:{}", (NOW + 600_000) / 60_000));
    }

    /// The iCal reader and this reader must name one occurrence the same way (the alarm id), or an alarm could ring twice.
    #[test]
    fn same_id_as_the_ical_reader() {
        let now = crate::alarms::now_ms();
        let at = (now + 3_600_000) / 60_000 * 60_000;
        let stamp = chrono::DateTime::from_timestamp_millis(at).unwrap().format("%Y%m%dT%H%M%SZ").to_string();
        let ics = format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:basefoo123@google.com\r\nSUMMARY:S\r\nDTSTART:{stamp}\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:series9@google.com\r\nSUMMARY:R\r\nDTSTART:{stamp}\r\nRRULE:FREQ=WEEKLY\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n");
        let mut from_ical: Vec<String> = crate::calendar::ical_events(&ics).into_iter().map(|e| e.id).collect();
        let v = json!({ "items": [
            { "id": "basefoo123", "summary": "S", "start": { "dateTime": rfc3339(at) } },
            { "id": format!("series9_{stamp}"), "recurringEventId": "series9", "summary": "R", "start": { "dateTime": rfc3339(at) } }] });
        let mut from_api: Vec<String> = parse(&v, now).into_iter().map(|e| e.id).collect();
        from_ical.sort();
        from_api.sort();
        assert_eq!(from_api.len(), 2);
        assert_eq!(from_api, from_ical);
    }

    #[test]
    fn meet_link_from_entry_points_and_none() {
        let v = json!({ "items": [
            { "id": "a", "summary": "A", "start": at(1000), "conferenceData": { "entryPoints": [
                { "entryPointType": "phone", "uri": "tel:+123" }, { "entryPointType": "video", "uri": "https://meet.google.com/xyz-abcd-efg" }] } },
            { "id": "b", "summary": "", "start": at(2000) },
            { "id": "c", "summary": "C", "start": at(3000), "location": "Room 4, see https://evil.example/x" }] });
        let ev = parse(&v, NOW);
        assert_eq!(ev[0].link, "https://meet.google.com/xyz-abcd-efg");
        assert_eq!((ev[1].title.as_str(), ev[1].link.as_str()), ("Meeting", ""));
        assert_eq!(ev[2].link, "");
    }

    #[test]
    fn skips_all_day_cancelled_declined_and_out_of_window() {
        let v = json!({ "items": [
            { "id": "d", "summary": "Holiday", "start": { "date": "2026-12-18" } },
            { "id": "x", "summary": "Gone", "status": "cancelled", "start": at(1000) },
            { "id": "n", "summary": "No", "start": at(1000), "attendees": [{ "responseStatus": "accepted" }, { "self": true, "responseStatus": "declined" }] },
            { "id": "y", "summary": "Yes", "start": at(1000), "attendees": [{ "self": true, "responseStatus": "accepted" }, { "responseStatus": "declined" }] },
            { "id": "old", "summary": "Old", "start": at(-2 * HOUR_MS) },
            { "id": "far", "summary": "Far", "start": at(3 * 86_400_000) },
            { "summary": "No id", "start": at(1000) }] });
        let ev = parse(&v, NOW);
        assert_eq!(ev.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Yes"]);
    }

    #[test]
    fn skips_events_mimi_made_from_its_own_alarms() {
        let v = json!({ "items": [
            { "id": "mimim0a1", "summary": "Mine", "start": at(1000), "extendedProperties": { "private": { "mimiAlarm": "m0a1" } } },
            { "id": "other", "summary": "Theirs", "start": at(2000), "extendedProperties": { "private": { "color": "red" } } },
            { "id": "plain", "summary": "Plain", "start": at(3000) }] });
        assert_eq!(parse(&v, NOW).iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["Theirs", "Plain"]);
    }

    #[test]
    fn limits_count_and_title_and_odd_input() {
        let items: Vec<Value> = (0..80).map(|i| json!({ "id": format!("e{i}"), "summary": "t".repeat(500), "start": at(1000 + i) })).collect();
        let ev = parse(&json!({ "items": items }), NOW);
        assert_eq!(ev.len(), MAX_EVENTS);
        assert_eq!(ev[0].title.chars().count(), 80);
        assert!(parse(&json!({}), NOW).is_empty() && parse(&json!({ "items": "x" }), NOW).is_empty() && parse(&json!({ "items": [1, null] }), NOW).is_empty());
    }
}
