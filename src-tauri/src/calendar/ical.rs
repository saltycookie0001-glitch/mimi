//! iCal parsing: events, time zones and repeat rules (RRULE).

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, TimeZone, Utc, Weekday};
use chrono_tz::Tz;

/// Where a calendar time lives: UTC ("...Z"), a named zone (TZID=Europe/Istanbul), or the PC's zone.
#[derive(Clone, Copy)]
enum Zone {
    Utc,
    Tz(Tz),
    Local,
}

#[derive(Clone, Copy)]
struct When {
    naive: NaiveDateTime, // wall-clock time in `zone`
    zone: Zone,
}

/// Wall-clock time in a zone -> Unix ms. A time in the spring-forward gap moves 1 hour later.
fn to_ms(naive: NaiveDateTime, zone: Zone) -> Option<i64> {
    let pick = |n: NaiveDateTime| -> Option<i64> {
        match zone {
            Zone::Utc => Some(Utc.from_utc_datetime(&n).timestamp_millis()),
            Zone::Tz(tz) => tz.from_local_datetime(&n).earliest().map(|d| d.timestamp_millis()),
            Zone::Local => Local.from_local_datetime(&n).earliest().map(|d| d.timestamp_millis()),
        }
    };
    pick(naive).or_else(|| pick(naive + chrono::Duration::hours(1)))
}

/// Unix ms -> wall-clock time in a zone.
fn to_naive(ms: i64, zone: Zone) -> NaiveDateTime {
    let utc = Utc.timestamp_millis_opt(ms).single().unwrap_or_default();
    match zone {
        Zone::Utc => utc.naive_utc(),
        Zone::Tz(tz) => utc.with_timezone(&tz).naive_local(),
        Zone::Local => utc.with_timezone(&Local).naive_local(),
    }
}

/// Parses "20261216T120000Z" or "20261216T120000" with an optional TZID parameter.
/// All-day dates (no time part) return None: they get no alarm.
// ponytail: a TZID that is not an IANA name (Outlook's "W. Europe Standard Time") is read
// as the PC's zone. Google uses IANA names. Upgrade: map Windows zone names.
fn parse_when(v: &str, params: &str) -> Option<When> {
    let v = v.trim();
    if v.len() < 15 {
        return None;
    }
    let naive = NaiveDateTime::parse_from_str(v.get(..15)?, "%Y%m%dT%H%M%S").ok()?; // get: no panic inside a multibyte char
    let zone = if v.ends_with('Z') {
        Zone::Utc
    } else {
        params
            .split(';')
            .find_map(|p| p.strip_prefix("TZID="))
            .and_then(|t| t.trim_matches('"').parse::<Tz>().ok())
            .map_or(Zone::Local, Zone::Tz)
    };
    Some(When { naive, zone })
}

/// iCal text escapes: \n \, \; \\ (a newline stays a newline so a link ends there).
fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(' ').or_else(|| line.strip_prefix('\t')) {
            if let Some(last) = out.last_mut() {
                last.push_str(rest);
            }
        } else {
            out.push(line.trim_end_matches('\r').to_string());
        }
    }
    out
}

struct Event {
    uid: String,
    summary: String,
    /// Texts that may hold a video-call link, in the order meeting::find_meeting_link searches them:
    /// X-GOOGLE-CONFERENCE, X-MICROSOFT-SKYPETEAMSMEETINGURL, LOCATION, URL, DESCRIPTION.
    link_texts: [String; 5],
    start: Option<When>,
    rrule: String,
    exdates: Vec<i64>,
    recurrence_id: Option<i64>,
    cancelled: bool,
}

fn parse(text: &str) -> Vec<Event> {
    let mut events = vec![];
    let mut cur: Option<Event> = None;
    for line in unfold(text) {
        if line == "BEGIN:VEVENT" {
            cur = Some(Event { uid: String::new(), summary: String::new(), link_texts: Default::default(), start: None, rrule: String::new(), exdates: vec![], recurrence_id: None, cancelled: false });
            continue;
        }
        if line == "END:VEVENT" {
            events.extend(cur.take());
            continue;
        }
        let Some(e) = cur.as_mut() else { continue };
        let Some((key, val)) = line.split_once(':') else { continue };
        let (name, params) = key.split_once(';').unwrap_or((key, ""));
        let ms = |v: &str| parse_when(v, params).and_then(|w| to_ms(w.naive, w.zone));
        match name {
            "UID" => e.uid = val.to_string(),
            "SUMMARY" => e.summary = val.replace("\\,", ",").replace("\\;", ";").replace("\\n", " ").replace("\\N", " ").replace("\\\\", "\\"),
            "X-GOOGLE-CONFERENCE" => e.link_texts[0] = unescape(val),
            "X-MICROSOFT-SKYPETEAMSMEETINGURL" => e.link_texts[1] = unescape(val),
            "LOCATION" => e.link_texts[2] = unescape(val),
            "URL" => e.link_texts[3] = unescape(val),
            "DESCRIPTION" => e.link_texts[4] = unescape(val),
            "DTSTART" => e.start = parse_when(val, params),
            "RRULE" => e.rrule = val.to_string(),
            "EXDATE" => e.exdates.extend(val.split(',').filter_map(ms)),
            "RECURRENCE-ID" => e.recurrence_id = ms(val),
            "STATUS" => e.cancelled = val == "CANCELLED",
            _ => {}
        }
    }
    events
}

/// "MO" -> (0, Monday), "1MO" -> (1, Monday), "-1FR" -> (-1, Friday).
fn byday(code: &str) -> Option<(i32, Weekday)> {
    if !code.is_ascii() {
        return None; // split_at would panic inside a multibyte char
    }
    let (num, day) = code.split_at(code.len().checked_sub(2)?);
    let wd = match day {
        "MO" => Weekday::Mon,
        "TU" => Weekday::Tue,
        "WE" => Weekday::Wed,
        "TH" => Weekday::Thu,
        "FR" => Weekday::Fri,
        "SA" => Weekday::Sat,
        "SU" => Weekday::Sun,
        _ => return None,
    };
    Some((num.trim_start_matches('+').parse().unwrap_or(0), wd))
}

fn days_in_month(d: NaiveDate) -> u32 {
    let (y, m) = if d.month() == 12 { (d.year() + 1, 1) } else { (d.year(), d.month() + 1) };
    NaiveDate::from_ymd_opt(y, m, 1).map_or(31, |n| n.pred_opt().map_or(31, |p| p.day()))
}

/// Start times (Unix ms) of a (maybe repeating) event in [from, to].
/// FREQ=DAILY/WEEKLY/MONTHLY/YEARLY with INTERVAL, COUNT, UNTIL, BYDAY (also "1MO", "-1FR"), BYMONTHDAY.
fn occurrences(start: When, rrule: &str, from: i64, to: i64) -> Vec<i64> {
    let in_range = |ms: i64| ms >= from && ms <= to;
    if rrule.is_empty() {
        return to_ms(start.naive, start.zone).filter(|ms| in_range(*ms)).into_iter().collect();
    }
    let part = |k: &str| rrule.split(';').find_map(|p| p.strip_prefix(k).and_then(|v| v.strip_prefix('=')));
    let freq = part("FREQ").unwrap_or("");
    let interval = part("INTERVAL").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1).max(1);
    let count = part("COUNT").and_then(|v| v.parse::<usize>().ok());
    let until = part("UNTIL").and_then(|v| match parse_when(v, "") {
        Some(w) => to_ms(w.naive, w.zone),
        None => to_ms(NaiveDate::parse_from_str(v.get(..8)?, "%Y%m%d").ok()?.and_hms_opt(23, 59, 59)?, start.zone),
    });
    let days: Vec<(i32, Weekday)> = part("BYDAY").map(|v| v.split(',').filter_map(byday).collect()).unwrap_or_default();
    let monthday: Option<u32> = part("BYMONTHDAY").and_then(|v| v.split(',').next()?.parse().ok());
    let (date0, time) = (start.naive.date(), start.naive.time());
    let week0 = date0 - chrono::Duration::days(date0.weekday().num_days_from_monday() as i64);
    let months = |d: NaiveDate| (d.year() - date0.year()) as i64 * 12 + d.month() as i64 - date0.month() as i64;

    // Without COUNT, jump close to `from` so old series (a weekly 1:1 since 2015) stay cheap.
    // All checks below use absolute positions from the start, so the jump keeps the INTERVAL rhythm.
    let first = if count.is_none() { ((to_naive(from, start.zone).date() - date0).num_days() - 45).max(0) } else { 0 };
    let last = (to_naive(to, start.zone).date() - date0).num_days() + 1;
    let mut out = vec![];
    let mut n = 0usize;
    for i in first..=last.min(first + 40_000) {
        let d = date0 + chrono::Duration::days(i);
        let hit = match freq {
            "DAILY" => i % interval == 0,
            "WEEKLY" => {
                let on_day = if days.is_empty() { d.weekday() == date0.weekday() } else { days.iter().any(|(_, w)| *w == d.weekday()) };
                on_day && ((d - chrono::Duration::days(d.weekday().num_days_from_monday() as i64)) - week0).num_days() / 7 % interval == 0
            }
            "MONTHLY" => {
                let day_ok = if !days.is_empty() {
                    let (nth, nth_back) = (((d.day() - 1) / 7 + 1) as i32, -(((days_in_month(d) - d.day()) / 7 + 1) as i32));
                    days.iter().any(|(k, w)| *w == d.weekday() && (*k == 0 || *k == nth || *k == nth_back))
                } else {
                    d.day() == monthday.unwrap_or(date0.day())
                };
                day_ok && months(d) % interval == 0
            }
            "YEARLY" => d.month() == date0.month() && d.day() == date0.day() && (d.year() - date0.year()) as i64 % interval == 0,
            _ => i == 0,
        };
        if !hit {
            continue;
        }
        let Some(ms) = to_ms(d.and_time(time), start.zone) else { continue };
        if until.is_some_and(|u| ms > u) || count.is_some_and(|c| n >= c) || ms > to {
            break;
        }
        n += 1;
        if in_range(ms) {
            out.push(ms);
        }
    }
    out
}

/// A meeting from the calendar: id, title, start (Unix ms) and its video-call link ("" if none).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CalEvent {
    pub id: String,
    pub title: String,
    pub at: i64,
    pub link: String,
}

/// Every meeting from 1 hour ago to 2 days ahead.
pub(super) fn upcoming(text: &str) -> Vec<CalEvent> {
    let now = Utc::now().timestamp_millis();
    let (from, to) = (now - 3_600_000, now + 2 * 86_400_000);
    let events = parse(text);
    // A single changed meeting of a series comes as its own event with RECURRENCE-ID.
    let moved: Vec<(String, i64)> = events.iter().filter_map(|e| Some((e.uid.clone(), e.recurrence_id?))).collect();
    let mut out = vec![];
    for e in &events {
        let Some(start) = e.start else { continue };
        if e.cancelled {
            continue;
        }
        let rule = if e.recurrence_id.is_some() { "" } else { e.rrule.as_str() };
        for ms in occurrences(start, rule, from, to) {
            if e.recurrence_id.is_none() && (e.exdates.contains(&ms) || moved.iter().any(|(u, r)| u == &e.uid && *r == ms)) {
                continue;
            }
            let title = if e.summary.trim().is_empty() { "Meeting".to_string() } else { e.summary.chars().take(80).collect() };
            let texts: Vec<&str> = e.link_texts.iter().map(String::as_str).collect();
            let link = crate::meeting::find_meeting_link(&texts).unwrap_or_default();
            out.push(CalEvent { id: format!("cal:{}:{}", e.uid.strip_suffix("@google.com").unwrap_or(&e.uid), ms / 60_000), title, at: ms, link });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(s: &str) -> i64 {
        to_ms(NaiveDateTime::parse_from_str(s, "%Y%m%dT%H%M%S").unwrap(), Zone::Local).unwrap()
    }
    fn fmt(v: &[i64]) -> Vec<String> {
        v.iter().map(|ms| to_naive(*ms, Zone::Local).format("%a %d %H:%M").to_string()).collect()
    }
    fn at(s: &str) -> When {
        When { naive: NaiveDateTime::parse_from_str(s, "%Y%m%dT%H%M%S").unwrap(), zone: Zone::Local }
    }

    #[test]
    fn weekly_daily_interval() {
        let (from, to) = (local("20261214T000000"), local("20261218T000000"));
        let start = at("20261207T093000"); // Monday
        assert_eq!(fmt(&occurrences(start, "FREQ=WEEKLY;BYDAY=MO,WE", from, to)), ["Mon 14 09:30", "Wed 16 09:30"]);
        assert!(occurrences(start, "FREQ=DAILY;COUNT=3", from, to).is_empty());
        assert!(occurrences(start, "FREQ=WEEKLY;INTERVAL=2", from, to).is_empty()); // 7th, 21st
    }

    #[test]
    fn monthly_nth_weekday_and_old_series() {
        let (from, to) = (local("20270101T000000"), local("20270131T000000"));
        // First Monday of each month, started Monday 7 Dec 2026 -> Monday 4 Jan 2027.
        assert_eq!(fmt(&occurrences(at("20261207T100000"), "FREQ=MONTHLY;BYDAY=1MO", from, to)), ["Mon 04 10:00"]);
        // Last Friday -> 29 Jan 2027.
        assert_eq!(fmt(&occurrences(at("20261225T100000"), "FREQ=MONTHLY;BYDAY=-1FR", from, to)), ["Fri 29 10:00"]);
        // A weekly series from 2015 still works.
        assert_eq!(occurrences(at("20150105T090000"), "FREQ=WEEKLY", from, to).len(), 4);
    }

    #[test]
    fn finds_the_meeting_link_in_google_and_zoom_events() {
        let soon = (Utc::now() + chrono::Duration::minutes(30)).format("%Y%m%dT%H%M%SZ").to_string();
        let ics = format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:g1\r\nSUMMARY:Sync\r\nDTSTART:{soon}\r\nDESCRIPTION:Join: <a href=\"https://meet.google.com/abc-defg-hij\">link</a>\\n\r\n more\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:z1\r\nSUMMARY:Zoom call\r\nDTSTART:{soon}\r\nLOCATION:https://us02web.zoom.us/j/84352341234?pwd=abc\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:n1\r\nSUMMARY:Room\r\nDTSTART:{soon}\r\nLOCATION:Room 4B\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:e1\r\nSUMMARY:Evil\r\nDTSTART:{soon}\r\nLOCATION:https://evil.example/zoom.us\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        );
        let ev = upcoming(&ics);
        let link = |t: &str| ev.iter().find(|e| e.title == t).map(|e| e.link.clone());
        assert_eq!(link("Sync").as_deref(), Some("https://meet.google.com/abc-defg-hij"));
        assert_eq!(link("Zoom call").as_deref(), Some("https://us02web.zoom.us/j/84352341234?pwd=abc"));
        assert_eq!(link("Room").as_deref(), Some(""));
        assert_eq!(link("Evil").as_deref(), Some(""));
    }

    #[test]
    fn parses_events_and_zones() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a1\r\nSUMMARY:Team sync\\, weekly\r\nDTSTART;TZID=America/New_York:20261216T120000\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:a2\r\nDTSTART;VALUE=DATE:20261216\r\nSUMMARY:Holiday\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let ev = parse(ics);
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0].summary, "Team sync, weekly");
        let w = ev[0].start.unwrap();
        // 12:00 in New York is 17:00 UTC in December.
        assert_eq!(to_ms(w.naive, w.zone), Some(Utc.with_ymd_and_hms(2026, 12, 16, 17, 0, 0).unwrap().timestamp_millis()));
        assert!(ev[1].start.is_none()); // all-day: no alarm
    }
}
