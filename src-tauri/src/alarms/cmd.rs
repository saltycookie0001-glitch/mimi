//! Alarm edit commands: change an alarm in place, and switch one on or off.

use super::{changed, next_on_days, now_ms, store, Alarm};
use chrono::{Days, Local, TimeZone};

/// When a switched-off alarm comes back on: a repeating one goes to its next day,
/// a one-off whose time has passed rolls forward to the same clock time on the next day that is still ahead.
fn comes_back(at: i64, planned: Option<i64>, days: &[u8], now: i64) -> i64 {
    if !days.is_empty() {
        return next_on_days(planned.unwrap_or(at), days).unwrap_or(at);
    }
    if at > now {
        return at;
    }
    let Some(base) = Local.timestamp_millis_opt(at).single() else { return now + 86_400_000 };
    (1..=400u64)
        .filter_map(|n| base.checked_add_days(Days::new(n)))
        .map(|d| d.timestamp_millis())
        .find(|t| *t > now)
        .unwrap_or(now + 86_400_000)
}

/// Switches an alarm off or on. Off: a snoozed alarm goes back to its planned time (so a later "on" does not keep
/// the snooze). On: a repeating alarm goes to its next day, a one-off in the past to the next day at the same time.
fn switch(a: &mut Alarm, off: bool, now: i64) {
    a.off = off;
    a.stage = 0;
    a.joined = false;
    if let Some(p) = a.planned.take()
        && a.source != "calendar"
    {
        a.at = p;
    }
    if !off && a.source != "calendar" {
        a.at = comes_back(a.at, None, &a.days, now);
    }
}

/// Saves the edit form: new name, time and repeat days of an alarm. A calendar alarm cannot be edited
/// (the calendar rewrites it on every refresh): the owner changes the meeting in the calendar.
#[tauri::command]
pub fn alarm_update(id: String, label: String, at: i64, days: Vec<u8>) -> Result<Alarm, String> {
    let label: String = label.trim().chars().take(80).collect();
    if at < now_ms() - 60_000 {
        return Err("That time has passed.".into());
    }
    let mut s = store();
    let a = s.alarms.iter_mut().find(|a| a.id == id).ok_or("That alarm is gone.")?;
    if a.source == "calendar" || a.stage == 3 {
        return Err("This alarm cannot be changed.".into());
    }
    a.label = if label.is_empty() { "Alarm".into() } else { label };
    a.at = at;
    let mut days: Vec<u8> = days.into_iter().filter(|d| *d < 7).collect();
    days.sort_unstable();
    days.dedup();
    a.days = days;
    a.stage = 0;
    a.planned = None;
    a.joined = false;
    a.off = false; // saving an alarm means it should ring
    let out = a.clone();
    s.alarms.sort_by_key(|a| a.at);
    changed(&s);
    Ok(out)
}

/// The on/off switch. A ringing alarm cannot be switched off (stop it instead).
#[tauri::command]
pub fn alarm_set_off(id: String, off: bool) {
    let mut s = store();
    let now = now_ms();
    if let Some(a) = s.alarms.iter_mut().find(|a| a.id == id) {
        if a.stage == 3 {
            changed(&s); // not switched: tell the list, so the switch shows the true state
            return;
        }
        if a.off == off {
            return;
        }
        switch(a, off, now);
        s.alarms.sort_by_key(|a| a.at);
        changed(&s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alarm(at: i64, days: Vec<u8>) -> Alarm {
        Alarm { id: "x".into(), label: "x".into(), at, days, source: "manual".into(), stage: 2, planned: None, link: String::new(), joined: false, off: false }
    }

    #[test]
    fn off_and_on_after_a_snooze_goes_back_to_the_planned_time() {
        let now = now_ms();
        let planned = now + 3_600_000;
        let mut a = alarm(now + 300_000, vec![0, 1, 2, 3, 4, 5, 6]);
        a.planned = Some(planned); // snoozed: rings in 5 min, planned an hour from now
        switch(&mut a, true, now);
        assert_eq!((a.at, a.planned, a.off), (planned, None, true));
        switch(&mut a, false, now);
        assert!(!a.off && a.planned.is_none());
        assert_eq!(a.at, planned); // the planned time, not the snooze time
    }

    #[test]
    fn old_file_without_off_loads_as_on() {
        let old = r#"{"alarms":[{"id":"a","label":"x","at":5,"days":[],"source":"manual","stage":0,"planned":null}],"dismissed":[]}"#;
        let s: super::super::Store = serde_json::from_str(old).unwrap();
        assert!(!s.alarms[0].off);
    }

    #[test]
    fn past_one_off_rolls_to_next_day_same_clock_time() {
        let now = now_ms();
        let past = now - 3 * 3_600_000;
        let back = comes_back(past, None, &[], now);
        assert!(back > now && back <= now + 25 * 3_600_000);
        let (a, b) = (Local.timestamp_millis_opt(past).unwrap(), Local.timestamp_millis_opt(back).unwrap());
        assert_eq!(a.time(), b.time());
    }

    #[test]
    fn future_one_off_and_repeats() {
        let now = now_ms();
        assert_eq!(comes_back(now + 60_000, None, &[], now), now + 60_000);
        let back = comes_back(now - 86_400_000, None, &[0, 1, 2, 3, 4, 5, 6], now);
        assert!(back > now && back <= now + 25 * 3_600_000);
    }
}
