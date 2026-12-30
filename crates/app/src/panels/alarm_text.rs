//! The pure text and list rules of the alarms (mimi-1.2: alarm-util.ts, home-next.ts).

use chrono::{DateTime, Datelike, Local, TimeZone};
use mimi_core::alarms::Alarm;

/// The words these rules need, in the language in use.
#[derive(Default, Clone)]
pub struct Words {
    /// Short weekday names, Sunday first.
    pub weekday: [String; 7],
    pub today: String,
    pub tomorrow: String,
    pub every_day: String,
    pub weekdays: String,
    /// Templates with {n}.
    pub u_d: String,
    pub u_h: String,
    pub u_min: String,
    /// Templates with {t}.
    pub in_t: String,
    pub in_lt_min: String,
    pub rings_in: String,
    pub rings_lt_min: String,
    pub default_label: String,
}

pub const ALL_DAYS: [u8; 7] = [0, 1, 2, 3, 4, 5, 6];
pub const WEEKDAYS: [u8; 5] = [1, 2, 3, 4, 5];
/// Day circles start on Monday; stored days count from Sunday = 0.
pub const CIRCLES: [u8; 7] = [1, 2, 3, 4, 5, 6, 0];
/// A one-off alarm can be set two weeks ahead.
pub const MAX_DAY: i64 = 13;
/// The ring's Snooze key.
pub const SNOOZE_MIN: u32 = 5;
/// The countdown on Home shows days from this many minutes.
const HOME_DAYS_AT: i64 = 100 * 60;

/// Puts `value` at the {name} of a template.
pub fn put(template: &str, name: &str, value: impl std::fmt::Display) -> String {
    template.replace(&format!("{{{name}}}"), &value.to_string())
}

#[derive(PartialEq, Eq, Debug, Clone, Copy)]
pub enum Kind {
    Once,
    Daily,
    Weekdays,
    Custom,
}

pub fn kind_of(days: &[u8]) -> Kind {
    let has = |d: &u8| days.contains(d);
    let count = ALL_DAYS.iter().filter(|d| has(d)).count();
    match count {
        0 => Kind::Once,
        7 => Kind::Daily,
        5 if WEEKDAYS.iter().all(has) => Kind::Weekdays,
        _ => Kind::Custom,
    }
}

pub fn toggle_day(days: &[u8], day: u8) -> Vec<u8> {
    let mut out: Vec<u8> = days.iter().copied().filter(|d| *d != day).collect();
    if out.len() == days.len() {
        out.push(day);
    }
    out.sort_unstable();
    out
}

/// Whole minutes until `at`, rounded up, never below 0.
pub fn minutes_left(at: i64, now: i64) -> i64 {
    ((at - now).max(0) + 59_999) / 60_000
}

/// "48 min", "2 h 5 min", "1 d 3 h" (zero parts left out).
pub fn duration(mins: i64, w: &Words) -> String {
    let (d, h, m) = (mins / 1440, mins / 60 % 24, mins % 60);
    let (first, second) = if d > 0 {
        (put(&w.u_d, "n", d), (h > 0).then(|| put(&w.u_h, "n", h)))
    } else if h > 0 {
        (put(&w.u_h, "n", h), (m > 0).then(|| put(&w.u_min, "n", m)))
    } else {
        (put(&w.u_min, "n", m), None)
    };
    second.map_or(first.clone(), |s| format!("{first} {s}"))
}

pub fn countdown(mins: i64, w: &Words) -> String {
    if mins < 1 { w.in_lt_min.clone() } else { put(&w.in_t, "t", duration(mins, w)) }
}

pub fn rings_in(mins: i64, w: &Words) -> String {
    if mins < 1 { w.rings_lt_min.clone() } else { put(&w.rings_in, "t", duration(mins, w)) }
}

/// The Home card: hours and minutes under 100 hours ("07:25"), then whole days ("4d"); true for days.
pub fn home_countdown(mins: i64) -> (String, bool) {
    let m = mins.max(0);
    if m >= HOME_DAYS_AT { (format!("{}d", m / 1440), true) } else { (format!("{:02}:{:02}", m / 60, m % 60), false) }
}

pub fn local(at: i64) -> DateTime<Local> {
    Local.timestamp_millis_opt(at).earliest().unwrap_or_else(Local::now)
}

/// "Today", "Tomorrow", else "Tue 17".
pub fn day_label(date: chrono::NaiveDate, today: chrono::NaiveDate, w: &Words) -> String {
    match (date - today).num_days() {
        0 => w.today.clone(),
        1 => w.tomorrow.clone(),
        _ => format!("{} {}", w.weekday[date.weekday().num_days_from_sunday() as usize], date.day()),
    }
}

/// "Every day", "Weekdays", "Mon, Wed", or for a one-off alarm its day.
pub fn when_text(days: &[u8], at: i64, now: DateTime<Local>, w: &Words) -> String {
    match kind_of(days) {
        Kind::Daily => w.every_day.clone(),
        Kind::Weekdays => w.weekdays.clone(),
        Kind::Custom => CIRCLES.iter().filter(|d| days.contains(d)).map(|d| w.weekday[usize::from(*d)].as_str()).collect::<Vec<_>>().join(", "),
        Kind::Once => day_label(local(at).date_naive(), now.date_naive(), w),
    }
}

/// The alarm that rings next: on, not ringing, earliest.
pub fn pick_next(list: &[Alarm]) -> Option<&Alarm> {
    list.iter().filter(|a| !a.off && a.stage < 3).min_by_key(|a| a.at)
}

/// The rows under the next alarm: switched-on ones by time, then switched-off ones.
pub fn later<'a>(list: &'a [Alarm], next: Option<&Alarm>) -> Vec<&'a Alarm> {
    let mut rest: Vec<&Alarm> = list.iter().filter(|a| next.is_none_or(|n| n.id != a.id)).collect();
    rest.sort_by_key(|a| (a.off, a.at));
    rest
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn words() -> Words {
        let s = str::to_owned;
        Words {
            weekday: ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].map(s),
            today: s("Today"),
            tomorrow: s("Tomorrow"),
            every_day: s("Every day"),
            weekdays: s("Weekdays"),
            u_d: s("{n} d"),
            u_h: s("{n} h"),
            u_min: s("{n} min"),
            in_t: s("in {t}"),
            in_lt_min: s("in less than a minute"),
            rings_in: s("Rings in {t}"),
            rings_lt_min: s("Rings in less than a minute"),
            default_label: s("Alarm"),
        }
    }

    /// Thursday 2026-12-17 10:00 local.
    pub fn now() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, 17, 10, 0, 0).unwrap()
    }

    fn alarm(id: &str, at: i64, stage: u8, off: bool) -> Alarm {
        Alarm { id: id.into(), at, stage, off, ..Default::default() }
    }

    #[test]
    fn the_next_alarm_is_the_earliest_one_that_is_on_and_quiet() {
        let list = [alarm("c", 300, 0, false), alarm("off", 100, 0, true), alarm("ring", 50, 3, false), alarm("a", 200, 0, false), alarm("b", 250, 0, false)];
        let next = pick_next(&list);
        assert_eq!(next.map(|a| a.id.as_str()), Some("a"));
        assert!(pick_next(&[alarm("x", 1, 0, true)]).is_none());
        assert_eq!(later(&list, next).iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["ring", "b", "c", "off"]);
    }

    #[test]
    fn countdown_text() {
        let w = words();
        assert_eq!([48, 60, 125, 1440 + 180].map(|m| duration(m, &w)), ["48 min", "1 h", "2 h 5 min", "1 d 3 h"]);
        assert_eq!(countdown(48, &w), "in 48 min");
        assert_eq!(countdown(0, &w), "in less than a minute");
        assert_eq!(rings_in(48, &w), "Rings in 48 min");
        assert_eq!((minutes_left(60_001, 0), minutes_left(0, 5)), (2, 0));
    }

    #[test]
    fn day_mask_and_when_text() {
        let w = words();
        assert_eq!([kind_of(&[]), kind_of(&ALL_DAYS), kind_of(&[5, 4, 3, 2, 1]), kind_of(&[1, 3])], [Kind::Once, Kind::Daily, Kind::Weekdays, Kind::Custom]);
        assert_eq!(toggle_day(&[1, 3], 2), [1, 2, 3]);
        assert_eq!(toggle_day(&[1, 2, 3], 2), [1, 3]);
        assert_eq!(when_text(&[3, 1], 0, now(), &w), "Mon, Wed");
        assert_eq!(when_text(&[], now().timestamp_millis() + 3_600_000, now(), &w), "Today");
        assert_eq!(when_text(&[], now().timestamp_millis() + 5 * 86_400_000, now(), &w), "Tue 22");
    }

    #[test]
    fn home_countdown_shows_days_from_100_hours() {
        let c = |m| home_countdown(m).0;
        assert_eq!([c(0), c(65), c(99 * 60 + 59), c(6000), c(30 * 1440), c(-5)], ["00:00", "01:05", "99:59", "4d", "30d", "00:00"]);
        assert!(home_countdown(6000).1 && !home_countdown(5999).1);
    }
}
