//! Alarm edit commands: change an alarm in place, and switch one on or off.

use super::{Alarm, changed, finish, gsync, minute_of, next_on_days, now_ms, snooze_alarm, store};
use chrono::{Days, Local, TimeZone};

/// When a switched-off alarm comes back on: a repeating one goes to its next day,
/// a one-off whose time has passed rolls forward to the same clock time on the next day that is still ahead.
fn comes_back(at: i64, planned: Option<i64>, clock: Option<u32>, days: &[u8], now: i64) -> i64 {
    if !days.is_empty() {
        return next_on_days(&Local, planned.unwrap_or(at), clock, days, Local::now()).unwrap_or(at);
    }
    if at > now {
        return at;
    }
    let Some(base) = Local.timestamp_millis_opt(at).single() else { return now + 86_400_000 };
    (1..=400u64).filter_map(|n| base.checked_add_days(Days::new(n))).map(|d| d.timestamp_millis()).find(|t| *t > now).unwrap_or(now + 86_400_000)
}

/// True when a snoozed repeat is saved with the clock time and days it already has.
fn same_repeat(a: &Alarm, at: i64, days: &[u8]) -> bool {
    let of = |t: i64| minute_of(&Local, t);
    let mut had = a.days.clone();
    had.sort_unstable();
    had.dedup();
    !a.off && !days.is_empty() && days == had && a.planned.is_some_and(|p| a.clock.or_else(|| of(p)) == of(at))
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
        a.at = comes_back(a.at, None, a.clock, &a.days, now);
    }
}
pub fn alarms_list() -> Vec<Alarm> {
    store().alarms.clone()
}
pub fn alarm_add(label: String, at: i64, days: Vec<u8>) -> Result<Alarm, String> {
    let label: String = label.trim().chars().take(80).collect();
    if at < now_ms() - 60_000 {
        return Err("That time has passed.".into());
    }
    let days: Vec<u8> = days.into_iter().filter(|d| *d < 7).collect();
    let mut rnd = [0u8; 6];
    let _ = getrandom::fill(&mut rnd);
    let id = format!("m{}", rnd.iter().map(|b| format!("{b:02x}")).collect::<String>());
    let stage = super::start_stage(at - now_ms()); // a short timer starts past its "soon" notice: no notice 1 s after it was set
    let alarm = Alarm { id, label: if label.is_empty() { "Alarm".into() } else { label }, at, days, source: "manual".into(), stage, ..Default::default() };
    let mut s = store();
    s.alarms.push(alarm.clone());
    s.alarms.sort_by_key(|a| a.at);
    changed(&mut s);
    Ok(alarm)
}

/// "I'm going!" on a ringing alarm, or × on a future one. A future one-off is gone for good, so its Google event goes too
/// (after a ring or a miss the event stays: it is history).
pub fn alarm_done(id: String) {
    let mut s = store();
    if let Some(i) = s.alarms.iter().position(|a| a.id == id) {
        let (gid, future) = (s.alarms[i].gcal_id.clone(), s.alarms[i].at > now_ms());
        finish(&mut s, i);
        let gone = !s.alarms.iter().any(|a| a.id == id);
        changed(&mut s);
        drop(s);
        if let Some(g) = gid.filter(|_| gone && future) {
            gsync::forget_event(id, g);
        }
    }
}

/// Deletes an alarm and its repeats (× on a repeating alarm).
pub fn alarm_delete(id: String) {
    let mut s = store();
    if let Some(i) = s.alarms.iter().position(|a| a.id == id) {
        let a = s.alarms.remove(i);
        let gid = a.gcal_id.clone();
        if a.source == "calendar" {
            s.dismissed.push(a.id);
        }
        changed(&mut s);
        drop(s);
        if let Some(g) = gid {
            gsync::forget_event(id, g);
        }
    }
}
pub fn alarm_snooze(id: String, minutes: u32) {
    let mut s = store();
    if let Some(a) = s.alarms.iter_mut().find(|a| a.id == id) {
        snooze_alarm(a, now_ms(), minutes);
        changed(&mut s);
    }
}

/// Saves the edit form: new name, time and repeat days of an alarm. A calendar alarm cannot be edited
/// (the calendar rewrites it on every refresh): the owner changes the meeting in the calendar.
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
    let mut days: Vec<u8> = days.into_iter().filter(|d| *d < 7).collect();
    days.sort_unstable();
    days.dedup();
    // A snoozed repeat saved with the same time and days (a new name) still rings at its snooze time.
    if !same_repeat(a, at, &days) {
        a.at = at;
        a.days = days;
        a.stage = 0;
        a.planned = None;
        a.clock = None;
        a.joined = false;
    }
    a.off = false; // saving an alarm means it should ring
    let out = a.clone();
    s.alarms.sort_by_key(|a| a.at);
    changed(&mut s);
    Ok(out)
}

/// The on/off switch. A ringing alarm cannot be switched off (stop it instead).
pub fn alarm_set_off(id: String, off: bool, tz: Option<String>) {
    let mut s = store();
    let now = now_ms();
    if let Some(a) = s.alarms.iter_mut().find(|a| a.id == id) {
        if a.stage == 3 {
            changed(&mut s); // not switched: tell the list, so the switch shows the true state
            return;
        }
        if a.off == off {
            return;
        }
        switch(a, off, now);
        let linked = a.gcal && a.source != "calendar";
        s.alarms.sort_by_key(|a| a.at);
        changed(&mut s);
        drop(s);
        if linked {
            gsync::follow_switch(id, tz); // Google follows in the background
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alarm(at: i64, days: Vec<u8>) -> Alarm {
        Alarm { id: "x".into(), label: "x".into(), at, days, source: "manual".into(), stage: 2, ..Default::default() }
    }

    #[test]
    fn alarm_add_starts_a_short_timer_past_its_notice() {
        // The Ask chat sets timers with alarm_add. At stage 0 the tick sent "soon" within 1 s, the notice covered the chat and ended it.
        let now = now_ms();
        let short = alarm_add("Timer".into(), now + 5 * 60_000, vec![]).unwrap();
        let long = alarm_add("Far".into(), now + 3 * 3_600_000, vec![]).unwrap();
        let (s1, s2) = {
            let s = store();
            (s.alarms.iter().find(|a| a.id == short.id).map(|a| a.stage), s.alarms.iter().find(|a| a.id == long.id).map(|a| a.stage))
        };
        store().alarms.retain(|a| a.id != short.id && a.id != long.id);
        assert_eq!(s1, Some(1), "5 min: past the 10-minute notice, the ring still comes");
        assert_eq!(s2, Some(0), "3 hours: keeps both notices");
    }

    #[test]
    fn off_and_on_after_a_snooze_goes_back_to_the_planned_time() {
        let now = now_ms() / 60_000 * 60_000; // a repeating alarm rings on a whole minute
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
    fn a_new_name_keeps_the_snooze_of_a_repeat() {
        let now = now_ms();
        let planned = now - 120_000; // snoozed two minutes past the planned time
        let mut a = alarm(now + 180_000, vec![5, 0, 1, 2, 3, 4, 6]);
        a.planned = Some(planned);
        // The form rolls a repeat forward, so it saves the same clock time on a later day.
        let tomorrow = (Local.timestamp_millis_opt(planned).unwrap() + chrono::Duration::days(1)).timestamp_millis();
        assert!(same_repeat(&a, tomorrow, &[0, 1, 2, 3, 4, 5, 6]));
        assert!(!same_repeat(&a, tomorrow + 3_600_000, &[0, 1, 2, 3, 4, 5, 6]), "a new time drops the snooze");
        assert!(!same_repeat(&a, tomorrow, &[1]), "new days drop the snooze");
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
        let back = comes_back(past, None, None, &[], now);
        assert!(back > now && back <= now + 25 * 3_600_000);
        let (a, b) = (Local.timestamp_millis_opt(past).unwrap(), Local.timestamp_millis_opt(back).unwrap());
        assert_eq!(a.time(), b.time());
    }

    #[test]
    fn future_one_off_and_repeats() {
        let now = now_ms();
        assert_eq!(comes_back(now + 60_000, None, None, &[], now), now + 60_000);
        let back = comes_back(now - 86_400_000, None, None, &[0, 1, 2, 3, 4, 5, 6], now);
        assert!(back > now && back <= now + 25 * 3_600_000);
    }
}
