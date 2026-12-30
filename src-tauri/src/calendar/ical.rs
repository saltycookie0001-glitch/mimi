//! iCal parsing: events, time zones and repeat rules (RRULE).

use super::zones::WINDOWS;
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Utc, Weekday};
use chrono_tz::Tz;

/// Where a calendar time lives: UTC ("...Z"), a named zone (TZID=Europe/Istanbul), or the PC's zone.
#[derive(Clone, Copy)]
enum Zone {
    Utc,
    Tz(Tz),
    Local,
    /// A TZID that Mimi does not know: no time can be given, so nothing rings at a guessed one.
    Unknown,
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
            Zone::Unknown => None,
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
        Zone::Local | Zone::Unknown => utc.with_timezone(&Local).naive_local(),
    }
}

/// An IANA name, a Windows name, or a path that ends in an IANA name ("/x.org/Europe/Berlin").
fn zone(tzid: &str) -> Zone {
    let name = tzid.trim().trim_matches('"');
    let name = WINDOWS.iter().find(|w| w.0 == name).map_or(name, |w| w.1);
    let parts: Vec<&str> = name.split('/').collect();
    (0..parts.len()).find_map(|i| parts[i..].join("/").parse::<Tz>().ok()).map_or(Zone::Unknown, Zone::Tz)
}

/// "NAME;PARAMS:value", split at the first ':' outside quotes (TZID="(UTC+03:00) Istanbul").
fn split_line(line: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    let at = line.char_indices().find(|(i, c)| {
        quoted ^= *c == '"';
        // Exchange writes TZID=tzone://Microsoft/Utc without quotes: that ':' is part of the name.
        *c == ':' && !quoted && !line[..*i].ends_with("TZID=tzone")
    })?;
    Some((&line[..at.0], &line[at.0 + 1..]))
}

/// Parses "20261216T120000Z" or "20261216T120000" with an optional TZID parameter.
/// All-day dates (no time part) return None: they get no alarm.
fn parse_when(v: &str, params: &str) -> Option<When> {
    let v = v.trim();
    if v.len() < 15 {
        return None;
    }
    let naive = NaiveDateTime::parse_from_str(v.get(..15)?, "%Y%m%dT%H%M%S").ok()?; // get: no panic inside a multibyte char
    let zone = if v.ends_with('Z') { Zone::Utc } else { params.split(';').find_map(|p| p.strip_prefix("TZID=")).map_or(Zone::Local, zone) };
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
    // Depth inside a nested block of an event (VALARM): its lines are not the meeting's.
    let mut nested = 0usize;
    for line in unfold(text) {
        if line == "BEGIN:VEVENT" {
            nested = 0;
            cur = Some(Event { uid: String::new(), summary: String::new(), link_texts: Default::default(), start: None, rrule: String::new(), exdates: vec![], recurrence_id: None, cancelled: false });
            continue;
        }
        if line == "END:VEVENT" {
            events.extend(cur.take());
            continue;
        }
        let Some(e) = cur.as_mut() else { continue };
        if line.starts_with("BEGIN:") {
            nested += 1;
            continue;
        }
        if line.starts_with("END:") {
            nested = nested.saturating_sub(1);
            continue;
        }
        if nested > 0 {
            continue;
        }
        let Some((key, val)) = split_line(&line) else { continue };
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

/// The parts of an RRULE that Mimi reads.
struct Rule<'a> {
    freq: &'a str,
    interval: i64,
    count: Option<usize>,
    until: Option<&'a str>,
    days: Vec<(i32, Weekday)>,
    monthdays: Vec<i32>,
    months: Vec<u32>,
    setpos: Vec<i32>,
    week_start: Weekday,
}

/// None: a part or a combination that Mimi does not understand. Guessing would ring on wrong days.
fn parse_rule(rrule: &str, time: NaiveTime) -> Option<Rule<'_>> {
    fn list<T>(v: &str, f: impl Fn(&str) -> Option<T>) -> Option<Vec<T>> {
        v.split(',').map(f).collect()
    }
    let within = |v: &str, max: i32| v.trim_start_matches('+').parse::<i32>().ok().filter(|n| *n != 0 && n.abs() <= max);
    let mut r = Rule { freq: "", interval: 1, count: None, until: None, days: vec![], monthdays: vec![], months: vec![], setpos: vec![], week_start: Weekday::Mon };
    for part in rrule.split(';').filter(|p| !p.is_empty()) {
        let (k, v) = part.split_once('=')?;
        match k {
            "FREQ" => r.freq = v,
            "INTERVAL" => r.interval = v.parse::<i64>().ok()?.max(1),
            "COUNT" => r.count = Some(v.parse().ok()?),
            "UNTIL" => r.until = Some(v),
            "BYDAY" => r.days = list(v, byday)?,
            "BYMONTHDAY" => r.monthdays = list(v, |x| within(x, 31))?,
            "BYMONTH" => r.months = list(v, |x| x.parse::<u32>().ok().filter(|m| (1..=12).contains(m)))?,
            "BYSETPOS" => r.setpos = list(v, |x| within(x, 366))?,
            "WKST" => r.week_start = byday(v)?.1,
            // The start's own time of day: it adds nothing. Any other value is not supported.
            "BYHOUR" if v.parse() == Ok(time.hour()) => {}
            "BYMINUTE" if v.parse() == Ok(time.minute()) => {}
            "BYSECOND" if v.parse() == Ok(time.second()) => {}
            _ => return None,
        }
    }
    let (monthly, yearly) = (r.freq == "MONTHLY", r.freq == "YEARLY");
    let ok = matches!(r.freq, "DAILY" | "WEEKLY" | "MONTHLY" | "YEARLY")
        && (monthly || (yearly && !r.months.is_empty()) || r.days.iter().all(|d| d.0 == 0))
        // In a year without BYMONTH, BYDAY and BYMONTHDAY name days of every month (RFC 5545): not supported.
        && (!yearly || (r.days.is_empty() && r.monthdays.is_empty()) || !r.months.is_empty())
        && (r.freq != "WEEKLY" || r.monthdays.is_empty())
        && (r.setpos.is_empty() || ((monthly || (yearly && r.months.len() == 1)) && !(r.days.is_empty() && r.monthdays.is_empty())));
    ok.then_some(r)
}

/// Is `d` one of the days of its month that the rule names? Without BYDAY and BYMONTHDAY: the start's day.
fn in_month(r: &Rule, d: NaiveDate, start_day: u32) -> bool {
    let len = days_in_month(d) as i32;
    let named = |d: NaiveDate| {
        let (nth, nth_back) = (((d.day() - 1) / 7 + 1) as i32, -((len - d.day() as i32) / 7 + 1));
        let weekday = r.days.is_empty() || r.days.iter().any(|(k, w)| *w == d.weekday() && (*k == 0 || *k == nth || *k == nth_back));
        let number = if r.monthdays.is_empty() { !r.days.is_empty() || d.day() == start_day } else { r.monthdays.iter().any(|m| d.day() as i32 == if *m > 0 { *m } else { len + 1 + *m }) };
        weekday && number
    };
    if !named(d) || r.setpos.is_empty() {
        return named(d);
    }
    let all: Vec<u32> = (1..=len as u32).filter(|n| d.with_day(*n).is_some_and(named)).collect();
    let Some(at) = all.iter().position(|n| *n == d.day()) else { return false };
    r.setpos.iter().any(|p| *p == at as i32 + 1 || *p == at as i32 - all.len() as i32)
}

/// Start times (Unix ms) of a (maybe repeating) event in [from, to].
/// FREQ=DAILY/WEEKLY/MONTHLY/YEARLY with INTERVAL, COUNT, UNTIL, BYDAY (also "1MO", "-1FR"), BYMONTHDAY (also -1),
/// BYMONTH, BYSETPOS and WKST. Any other rule: only the start itself, which is certain (see `unreadable`).
fn occurrences(start: When, rrule: &str, from: i64, to: i64) -> Vec<i64> {
    let in_range = |ms: i64| ms >= from && ms <= to;
    let once = || to_ms(start.naive, start.zone).filter(|ms| in_range(*ms)).into_iter().collect();
    if rrule.is_empty() {
        return once();
    }
    let Some(rule) = parse_rule(rrule, start.naive.time()) else { return once() };
    let until = rule.until.and_then(|v| match parse_when(v, "") {
        Some(w) => to_ms(w.naive, w.zone),
        None => to_ms(NaiveDate::parse_from_str(v.get(..8)?, "%Y%m%d").ok()?.and_hms_opt(23, 59, 59)?, start.zone),
    });
    let (date0, time) = (start.naive.date(), start.naive.time());
    let week = |d: NaiveDate| d - chrono::Duration::days(((d.weekday().num_days_from_monday() + 7 - rule.week_start.num_days_from_monday()) % 7) as i64);
    let months = |d: NaiveDate| (d.year() - date0.year()) as i64 * 12 + d.month() as i64 - date0.month() as i64;
    let in_months = |d: NaiveDate| rule.months.is_empty() || rule.months.contains(&d.month());

    // Without COUNT, jump close to `from` so old series (a weekly 1:1 since 2015) stay cheap.
    // All checks below use absolute positions from the start, so the jump keeps the INTERVAL rhythm.
    let first = if rule.count.is_none() { ((to_naive(from, start.zone).date() - date0).num_days() - 45).max(0) } else { 0 };
    let last = (to_naive(to, start.zone).date() - date0).num_days() + 1;
    let mut out = vec![];
    let mut n = 0usize;
    for i in first..=last.min(first + 40_000) {
        let d = date0 + chrono::Duration::days(i);
        let hit = match rule.freq {
            "DAILY" => {
                i % rule.interval == 0 && in_months(d) && (rule.days.is_empty() || rule.days.iter().any(|(_, w)| *w == d.weekday())) && (rule.monthdays.is_empty() || in_month(&rule, d, date0.day()))
            }
            "WEEKLY" => {
                let on_day = if rule.days.is_empty() { d.weekday() == date0.weekday() } else { rule.days.iter().any(|(_, w)| *w == d.weekday()) };
                on_day && in_months(d) && (week(d) - week(date0)).num_days() / 7 % rule.interval == 0
            }
            "MONTHLY" => months(d) % rule.interval == 0 && in_months(d) && in_month(&rule, d, date0.day()),
            _ => {
                let month_ok = if rule.months.is_empty() { d.month() == date0.month() } else { in_months(d) };
                (d.year() - date0.year()) as i64 % rule.interval == 0 && month_ok && in_month(&rule, d, date0.day())
            }
        };
        if !hit {
            continue;
        }
        let Some(ms) = to_ms(d.and_time(time), start.zone) else { continue };
        if until.is_some_and(|u| ms > u) || rule.count.is_some_and(|c| n >= c) || ms > to {
            break;
        }
        n += 1;
        if in_range(ms) {
            out.push(ms);
        }
    }
    out
}

/// How many meetings of the feed that could still ring have a time zone or a repeat rule that Mimi cannot read.
pub(super) fn unreadable(text: &str) -> usize {
    let now = Utc::now().naive_utc();
    let today = now.format("%Y%m%d").to_string();
    parse(text)
        .iter()
        .filter(|e| !e.cancelled)
        .filter(|e| {
            let Some(start) = e.start else { return false };
            let ended = e.rrule.split(';').any(|p| p.strip_prefix("UNTIL=").and_then(|v| v.get(..8)).is_some_and(|v| v < today.as_str()));
            let repeats = !e.rrule.is_empty() && e.recurrence_id.is_none() && !ended;
            let near = (start.naive - now).num_days().abs() <= 3;
            (matches!(start.zone, Zone::Unknown) && (repeats || near)) || (repeats && parse_rule(&e.rrule, start.naive.time()).is_none())
        })
        .count()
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

    fn days(start: &str, rule: &str, from: &str, to: &str) -> Vec<String> {
        fmt(&occurrences(at(start), rule, local(from), local(to)))
    }

    /// A reminder block has its own SUMMARY, DESCRIPTION and UID: they are not the meeting's.
    #[test]
    fn a_reminder_block_does_not_overwrite_the_meeting() {
        let ics = "BEGIN:VEVENT\r\nUID:m1\r\nSUMMARY:Sync\r\nDTSTART:20270104T090000Z\r\nDESCRIPTION:https://us02web.zoom.us/j/84352341234\r\nBEGIN:VALARM\r\nUID:alarm-1\r\nSUMMARY:Reminder\r\nDESCRIPTION:This is an event reminder\r\nEND:VALARM\r\nSTATUS:CONFIRMED\r\nEND:VEVENT\r\n";
        let e = &parse(ics)[0];
        assert_eq!((e.uid.as_str(), e.summary.as_str(), e.link_texts[4].as_str()), ("m1", "Sync", "https://us02web.zoom.us/j/84352341234"));
    }

    #[test]
    fn daily_byday_setpos_and_days_from_the_end() {
        // Friday 1 Jan 2027: Saturday and Sunday are not weekdays.
        assert_eq!(days("20270101T090000", "FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR", "20270101T000000", "20270104T230000"), ["Fri 01 09:00", "Mon 04 09:00"]);
        // The last weekday of January 2027 only.
        assert_eq!(days("20261231T100000", "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", "20270101T000000", "20270131T230000"), ["Fri 29 10:00"]);
        assert_eq!(days("20261231T100000", "FREQ=MONTHLY;BYMONTHDAY=-1", "20270201T000000", "20270228T230000"), ["Sun 28 10:00"]);
        // Two weeks apart, with a week that starts on Sunday (Outlook).
        assert_eq!(days("20270103T080000", "FREQ=WEEKLY;INTERVAL=2;BYDAY=SU,MO;WKST=SU", "20270104T000000", "20270118T230000"), ["Mon 04 08:00", "Sun 17 08:00", "Mon 18 08:00"]);
        assert_eq!(days("20260308T080000", "FREQ=YEARLY;BYMONTH=3;BYDAY=2SU", "20270301T000000", "20270331T230000"), ["Sun 14 08:00"]);
    }

    /// Not understood: only the start rings, and the feed is reported.
    #[test]
    fn a_rule_or_zone_that_is_not_understood_rings_at_no_guessed_time() {
        // A time of day that only repeats the start's time changes nothing: the series keeps its days.
        let same = "FREQ=DAILY;BYHOUR=9;BYMINUTE=0;BYSECOND=0";
        assert_eq!(days("20270104T090000", same, "20270104T000000", "20270106T235959"), ["Mon 04 09:00", "Tue 05 09:00", "Wed 06 09:00"]);
        assert_eq!(days("20270104T090000", "FREQ=DAILY;BYHOUR=10", "20270104T000000", "20270106T235959"), ["Mon 04 09:00"]);
        assert!(days("20270104T090000", "FREQ=HOURLY", "20270105T000000", "20270106T000000").is_empty());
        assert_eq!(days("20270104T090000", "FREQ=WEEKLY;BYWEEKNO=2", "20270104T000000", "20270131T000000"), ["Mon 04 09:00"]);
        let soon = (Utc::now() + chrono::Duration::hours(3)).format("%Y%m%dT%H%M%S").to_string();
        let ics = format!("BEGIN:VEVENT\r\nUID:x\r\nDTSTART;TZID=\"Custom Zone\":{soon}\r\nEND:VEVENT\r\n");
        assert!(upcoming(&ics).is_empty());
        assert_eq!(unreadable(&ics), 1);
        assert_eq!(unreadable(&format!("BEGIN:VEVENT\r\nUID:y\r\nDTSTART:{soon}Z\r\nEND:VEVENT\r\n")), 0);
    }

    /// Windows names and quoted names with ':' keep the right time, also over a DST change.
    #[test]
    fn windows_zone_names_and_dst() {
        let utc = |line: &str| {
            let (key, val) = split_line(line).unwrap();
            let w = parse_when(val, key.split_once(';').unwrap().1).unwrap();
            to_ms(w.naive, w.zone).map(|ms| Utc.timestamp_millis_opt(ms).unwrap().format("%d %H:%M").to_string())
        };
        assert_eq!(utc("DTSTART;TZID=tzone://Microsoft/Utc:20270104T090000").as_deref(), Some("04 09:00"));
        assert_eq!(utc("DTSTART;TZID=\"tzone://Microsoft/Utc\":20270104T090000").as_deref(), Some("04 09:00"));
        // Berlin: UTC+1 on 27 March 2027, UTC+2 on 29 March.
        assert_eq!(utc("DTSTART;TZID=W. Europe Standard Time:20270327T090000").as_deref(), Some("27 08:00"));
        assert_eq!(utc("DTSTART;TZID=\"W. Europe Standard Time\":20270329T090000").as_deref(), Some("29 07:00"));
        // Kazakhstan and Mexico changed their offsets: these names must not point to a city that left the zone.
        assert_eq!(utc("DTSTART;TZID=Central Asia Standard Time:20270104T090000").as_deref(), Some("04 03:00"));
        assert_eq!(utc("DTSTART;TZID=Mountain Standard Time (Mexico):20270104T090000").as_deref(), Some("04 16:00"));
        // A time that the spring change skips moves an hour on.
        assert_eq!(utc("DTSTART;TZID=Europe/Berlin:20270328T023000").as_deref(), Some("28 01:30"));
        assert_eq!(utc("DTSTART;TZID=/freeassociation.sourceforge.net/Europe/Berlin:20270329T090000").as_deref(), Some("29 07:00"));
        assert_eq!(split_line("DTSTART;TZID=\"(UTC+03:00) Istanbul\":20270104T090000"), Some(("DTSTART;TZID=\"(UTC+03:00) Istanbul\"", "20270104T090000")));
        // A weekly series keeps its wall time over the change.
        let start = When { naive: NaiveDateTime::parse_from_str("20270322T090000", "%Y%m%dT%H%M%S").unwrap(), zone: zone("W. Europe Standard Time") };
        let week: Vec<i64> = occurrences(start, "FREQ=WEEKLY", 1_800_000_000_000, 1_807_000_000_000);
        let hours: Vec<String> = week.iter().take(2).map(|ms| Utc.timestamp_millis_opt(*ms).unwrap().format("%H").to_string()).collect();
        assert_eq!(hours, ["08", "07"]);
        for (windows, iana) in WINDOWS {
            assert!(iana.parse::<Tz>().is_ok(), "{windows}: {iana}");
        }
    }
}
