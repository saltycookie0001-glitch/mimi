//! The state of the edit form and the guard of the Stop key (mimi-1.2: alarm-edit.ts, ring-guard.ts). Pure.

use super::alarm_parse::parse;
use super::alarm_text::{MAX_DAY, Words, local};
use chrono::{DateTime, Datelike, Days, Local, NaiveDate, Timelike};
use mimi_core::alarms::Alarm;

#[derive(Clone, PartialEq, Debug)]
pub struct Draft {
    /// The alarm that is edited; None: a new one.
    pub id: Option<String>,
    /// Minutes of the day, 0..1439.
    pub mins: i64,
    /// Days ahead of a one-off alarm.
    pub day_off: i64,
    pub days: Vec<u8>,
    /// The time was changed by hand: typed text does not replace it.
    pub touched: bool,
    /// The day the form opened: a form left open past midnight keeps its date.
    pub base: NaiveDate,
    pub name: String,
    /// A calendar meeting: the calendar owns it.
    pub read_only: bool,
}

/// The time of `mins` on `date`, local; a time in the spring-forward gap moves an hour on.
fn on(date: NaiveDate, mins: i64) -> Option<DateTime<Local>> {
    let time = date.and_hms_opt((mins / 60) as u32, (mins % 60) as u32, 0)?;
    time.and_local_timezone(Local).earliest().or_else(|| (time + chrono::Duration::hours(1)).and_local_timezone(Local).earliest())
}

fn minute_of(t: DateTime<Local>) -> i64 {
    i64::from(t.hour() * 60 + t.minute())
}

impl Draft {
    /// A new alarm starts 30 minutes from now, on a 5-minute mark.
    pub fn new(alarm: Option<&Alarm>, now: DateTime<Local>) -> Self {
        // A repeat opens on the time it is meant for, not on a snooze or a time that a DST day moved.
        let at = alarm.map_or_else(|| (now.timestamp_millis() + 30 * 60_000 + 299_999) / 300_000 * 300_000, |a| a.planned.filter(|_| !a.days.is_empty()).unwrap_or(a.at));
        let at = local(at);
        let clock = alarm.filter(|a| !a.days.is_empty()).and_then(|a| a.clock);
        let base = now.date_naive();
        let mut draft = Self {
            id: alarm.map(|a| a.id.clone()),
            mins: clock.map_or_else(|| minute_of(at), i64::from),
            day_off: (at.date_naive() - base).num_days().clamp(0, MAX_DAY),
            days: alarm.map(|a| a.days.clone()).unwrap_or_default(),
            touched: false,
            base,
            name: alarm.map(|a| a.label.clone()).unwrap_or_default(),
            read_only: alarm.is_some_and(|a| a.source == "calendar"),
        };
        // A one-off that has passed (switched off): the next day.
        if draft.days.is_empty() && draft.target(now) <= now.timestamp_millis() && draft.day_off < MAX_DAY {
            draft.day_off += 1;
        }
        draft
    }

    /// The date of a one-off alarm.
    pub fn date(&self) -> NaiveDate {
        self.base + Days::new(self.day_off.max(0) as u64)
    }

    /// The next time the form means: a repeat gives the next matching day after now; a one-off may be in the past.
    pub fn target(&self, now: DateTime<Local>) -> i64 {
        let found = if self.days.is_empty() {
            on(self.date(), self.mins)
        } else {
            (0..8).filter_map(|i| on(now.date_naive() + Days::new(i), self.mins)).find(|t| *t > now && self.days.contains(&(t.weekday().num_days_from_sunday() as u8)))
        };
        found.map_or(0, |t| t.timestamp_millis())
    }

    pub fn step_mins(&mut self, delta: i64) {
        self.mins = (self.mins + delta).rem_euclid(1440);
        self.touched = true;
    }

    pub fn step_day(&mut self, delta: i64) {
        self.day_off = (self.day_off + delta).clamp(0, MAX_DAY);
        self.touched = true;
    }

    /// The "+5 min" chips: that long from now, once.
    pub fn set_from_now(&mut self, minutes: i64, now: DateTime<Local>) {
        let at = now + chrono::Duration::minutes(minutes);
        self.mins = minute_of(at);
        self.day_off = (at.date_naive() - self.base).num_days().clamp(0, MAX_DAY);
        self.days.clear();
        self.touched = true;
    }

    /// (label, time, days) to save; None: the time has passed. Typed text with a time ("in 25 min Tea") wins on a new
    /// alarm while the time was not touched.
    pub fn result(&self, now: DateTime<Local>, w: &Words) -> Option<(String, i64, Vec<u8>)> {
        let typed = (self.id.is_none() && !self.touched).then(|| parse(&self.name, now).ok()).flatten();
        let (label, at, days) = typed.map_or_else(|| (self.name.trim().to_owned(), self.target(now), self.days.clone()), |p| (p.label, p.at, p.days));
        let label = if label.is_empty() { w.default_label.clone() } else { label };
        (at > now.timestamp_millis()).then_some((label, at, days))
    }
}

/// A key press stops the ring only when the ring is old enough and the key did not repeat, so that an Enter typed in
/// another window cannot stop it. A mouse click always counts.
pub const GUARD_MS: i64 = 800;

pub fn key_may_stop(ring_began: i64, now: i64, repeat: bool) -> bool {
    !repeat && now - ring_began >= GUARD_MS
}

#[cfg(test)]
mod tests {
    use super::super::alarm_text::tests::{now, words};
    use super::*;

    fn day(at: i64) -> u32 {
        local(at).day()
    }

    #[test]
    fn a_new_alarm_is_30_minutes_ahead_on_a_5_minute_mark() {
        let d = Draft::new(None, now() + chrono::Duration::minutes(2));
        assert_eq!((d.mins, d.day_off, d.id, d.touched), (10 * 60 + 35, 0, None, false));
    }

    #[test]
    fn target_of_a_one_off_and_of_a_repeat() {
        let mut d = Draft::new(None, now());
        d.mins = 11 * 60;
        assert_eq!(day(d.target(now())), 17);
        d.step_day(2);
        assert_eq!(day(d.target(now())), 19);
        (d.day_off, d.mins) = (0, 9 * 60);
        assert!(d.target(now()) < now().timestamp_millis(), "passed: the form says so");
        d.days = vec![1, 2, 3, 4, 5];
        assert_eq!(day(d.target(now())), 18, "09:00 has passed on Thursday: Friday");
        (d.days, d.mins) = (vec![4], 11 * 60);
        assert_eq!(day(d.target(now())), 17);
        d.mins = 0;
        d.step_mins(-1);
        assert_eq!(d.mins, 1439);
        d.step_mins(1);
        assert_eq!(d.mins, 0);
    }

    #[test]
    fn a_one_off_counts_from_the_day_the_form_opened() {
        let mut d = Draft::new(None, now() - chrono::Duration::hours(12));
        (d.mins, d.day_off) = (8 * 60, 1);
        assert_eq!(day(d.target(now() + chrono::Duration::hours(15))), 17);
    }

    #[test]
    fn a_switched_off_past_alarm_opens_on_the_next_day() {
        let past = Alarm { id: "a".into(), label: "Gym".into(), at: now().timestamp_millis() - 3_600_000, off: true, ..Default::default() };
        let d = Draft::new(Some(&past), now());
        assert_eq!((d.mins, d.day_off, d.name.as_str()), (9 * 60, 1, "Gym"));
    }

    #[test]
    fn a_snoozed_repeat_keeps_its_planned_time_in_the_form() {
        let planned = now().timestamp_millis() - 120_000; // 09:58 of today, snoozed to 10:03
        let mut a = Alarm { id: "a".into(), label: "Gym".into(), at: planned + 300_000, days: vec![0, 1, 2, 3, 4, 5, 6], planned: Some(planned), ..Default::default() };
        let d = Draft::new(Some(&a), now());
        assert_eq!(d.mins, 9 * 60 + 58);
        let saved = d.result(now(), &words()).unwrap().1;
        assert_eq!(minute_of(local(saved)), 9 * 60 + 58);
        assert!(saved > now().timestamp_millis(), "a passed time of a repeat is the next day, so the save is taken");
        a.clock = Some(9 * 60);
        assert_eq!(Draft::new(Some(&a), now()).mins, 9 * 60);
    }

    #[test]
    fn save_takes_typed_text_only_on_an_untouched_new_alarm() {
        let (w, t) = (words(), now().timestamp_millis());
        let mut d = Draft::new(None, now());
        d.name = "in 25 min Tea".into();
        assert_eq!(d.result(now(), &w), Some(("Tea".into(), t + 25 * 60_000, vec![])));
        d.step_mins(1);
        assert_eq!(d.result(now(), &w).unwrap().0, "in 25 min Tea");
        d.name = "  ".into();
        assert_eq!(d.result(now(), &w).unwrap().0, "Alarm");
        d.mins = 0;
        assert_eq!(d.result(now(), &w), None, "passed");
    }

    #[test]
    fn a_key_stops_the_ring_only_after_800_ms_and_not_when_held() {
        assert!(!key_may_stop(1_000, 1_000 + GUARD_MS - 1, false));
        assert!(key_may_stop(1_000, 1_000 + GUARD_MS, false));
        assert!(!key_may_stop(1_000, 9_000, true));
    }
}
