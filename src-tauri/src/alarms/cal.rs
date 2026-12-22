//! Calendar meetings as alarms: the calendar reader hands over its events, this keeps the list in step.

use super::{changed, now_ms, store, Alarm, LATE_MS};
use crate::calendar::CalEvent;

/// The video-call link of an alarm (for meeting_join).
pub fn link_of(id: &str) -> Option<String> {
    store().alarms.iter().find(|a| a.id == id && a.source == "calendar").map(|a| a.link.clone()).filter(|l| !l.is_empty())
}

/// True for an event Mimi made itself from an alarm: "cal:<series id>:<minute>" with a series id that is some alarm's `gcal_id`.
/// The Google reader skips these by their private property; this also covers the iCal fallback, which cannot see properties.
fn is_own(event_id: &str, own: &[&str]) -> bool {
    event_id.strip_prefix("cal:").and_then(|r| r.rsplit_once(':')).is_some_and(|(series, _)| own.contains(&series))
}

/// Replaces the calendar alarms with fresh events from the calendar.
pub fn set_calendar(events: Vec<CalEvent>) {
    apply(events, true);
}

/// Some source could not be read: add and update the events that did arrive, remove nothing
/// (the failed source keeps its alarms). A removed calendar is dropped by `remove_events`.
pub fn set_calendar_partial(events: Vec<CalEvent>) {
    apply(events, false);
}

/// Drops the calendar alarms of these events (a calendar was removed), except one that rings or is snoozed.
pub fn remove_events(ids: &[String]) {
    let mut s = store();
    s.alarms.retain(|a| a.source != "calendar" || a.stage == 3 || a.planned.is_some() || !ids.contains(&a.id));
    changed(&s);
}

fn apply(events: Vec<CalEvent>, prune: bool) {
    let own: Vec<String> = store().alarms.iter().filter_map(|a| a.gcal_id.clone()).collect();
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    let events: Vec<CalEvent> = events.into_iter().filter(|e| !is_own(&e.id, &own)).collect();
    crate::meeting::remember(&events);
    let mut s = store();
    let ids: Vec<&String> = events.iter().map(|e| &e.id).collect();
    if prune {
        s.dismissed.retain(|d| ids.contains(&d));
        // Keep a calendar alarm that rings or is snoozed, even when its event left the window.
        s.alarms.retain(|a| a.source != "calendar" || a.stage == 3 || a.planned.is_some() || ids.contains(&&a.id));
    }
    for CalEvent { id, title: label, at, link } in &events {
        if s.dismissed.contains(id) || at - now_ms() < -LATE_MS {
            continue;
        }
        match s.alarms.iter_mut().find(|a| &a.id == id) {
            Some(a) if a.stage == 3 => {}
            Some(a) => {
                if a.at != *at && a.planned.is_none() {
                    a.at = *at;
                    a.stage = 0;
                    a.joined = false; // moved meeting: offer Join again
                }
                a.label = label.clone();
                a.link = link.clone();
            }
            None => s.alarms.push(Alarm { id: id.clone(), label: label.clone(), at: *at, source: "calendar".into(), link: link.clone(), ..Default::default() }),
        }
    }
    s.alarms.sort_by_key(|a| a.at);
    changed(&s);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_events_are_recognised_by_series_id() {
        let own = ["mimim1a2b3c4d5e6", "abc123"];
        assert!(is_own("cal:mimim1a2b3c4d5e6:29999999", &own)); // a recurring instance or a single event
        assert!(is_own("cal:abc123:5", &own));
        assert!(!is_own("cal:mimim1a2b3c4d5e7:5", &own)); // another series
        assert!(!is_own("cal:other_mimim1a2b3c4d5e6:5", &own));
        assert!(!is_own("mimim1a2b3c4d5e6", &own)); // not a calendar id
        assert!(!is_own("cal:abc123", &[]));
    }

    fn ev(id: &str, title: &str) -> CalEvent {
        CalEvent { id: id.into(), title: title.into(), at: now_ms() + 3_600_000, link: String::new() }
    }
    fn has(id: &str) -> bool {
        store().alarms.iter().any(|a| a.id == id)
    }

    /// One source fails, one is healthy: the healthy events update (title changes, new event) and the failed source keeps its alarms.
    #[test]
    fn a_failing_source_does_not_block_the_healthy_one() {
        set_calendar_partial(vec![ev("cal:ptest-a:1", "A old"), ev("cal:ptest-b:1", "B")]); // upsert only: the store is shared with other tests
        set_calendar_partial(vec![ev("cal:ptest-a:1", "A new"), ev("cal:ptest-a:2", "A second")]); // B is not read
        let s = store();
        assert_eq!(s.alarms.iter().find(|a| a.id == "cal:ptest-a:1").unwrap().label, "A new");
        drop(s);
        assert!(has("cal:ptest-a:2") && has("cal:ptest-b:1"), "new event added, failed source kept");
    }

    /// A removed calendar's alarms go, even while another source fails (nothing else is touched).
    #[test]
    fn a_removed_calendar_drops_its_alarms() {
        set_calendar_partial(vec![ev("cal:rtest-a:1", "A"), ev("cal:rtest-b:1", "B")]);
        remove_events(&["cal:rtest-b:1".to_string()]);
        assert!(has("cal:rtest-a:1") && !has("cal:rtest-b:1"));
    }
}
