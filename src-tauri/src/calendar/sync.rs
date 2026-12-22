//! One reading round: the Google login (when on) and every connected calendar, merged into the alarms.
//! Offline or a failing source: its last good events (calendar-cache.json, key "api" for the Google login) are used,
//! so alarms keep ringing. A source with no cache is skipped: the others still update (upsert only, nothing is wiped).

use super::{feed, ical, store, CalEvent, CalInfo, CalStatus};
use std::collections::HashMap;
use tauri::AppHandle;

/// Cache key of the Google login.
const API: &str = "api";

pub struct Reader {
    cache: store::Cache,
    synced: HashMap<String, i64>,
}

impl Reader {
    pub fn new() -> Self {
        Reader { cache: store::load_cache(), synced: HashMap::new() }
    }
}

/// The same meeting in two calendars (or through the Google login and a link) rings once.
pub(super) fn merge(parts: Vec<Vec<CalEvent>>) -> Vec<CalEvent> {
    let mut seen = std::collections::HashSet::new();
    parts.into_iter().flatten().filter(|e| seen.insert((e.at, e.title.clone()))).collect()
}

/// Set by an explicit Google logout (gcal.rs): only then are the Google events and alarms removed.
/// "expired" or an unreadable credential is a failing source, not a logout.
static LOGGED_OUT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn api_logged_out() {
    LOGGED_OUT.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Ids of an old event list that the new list no longer has (a moved or deleted meeting).
fn missing(old: &[CalEvent], new: &[CalEvent]) -> Vec<String> {
    old.iter().filter(|o| !new.iter().any(|n| n.id == o.id)).map(|o| o.id.clone()).collect()
}

/// An id that a source dropped but another source still has is not gone: its alarm stays as it is.
fn really_gone(mut ids: Vec<String>, events: &[CalEvent]) -> Vec<String> {
    ids.retain(|id| !events.iter().any(|e| &e.id == id));
    ids
}

pub fn read_all(app: &AppHandle, http: &reqwest::blocking::Client, rd: &mut Reader) -> CalStatus {
    // A damaged list file is not "no calendars": keep every alarm and try again soon.
    let cfg = match store::load_checked() {
        Ok(c) => c,
        Err(e) => return CalStatus { connected: true, error: e, retry: true, ..Default::default() },
    };
    let gstate = crate::gcal::state();
    let api_on = gstate == "on";
    let logged_out = LOGGED_OUT.swap(false, std::sync::atomic::Ordering::SeqCst);
    let legacy = store::legacy_pending();
    let api_cached = !api_on && !logged_out && rd.cache.contains_key(API); // expired or unreadable: keep what we have
    let mut st = CalStatus { connected: api_on || api_cached || legacy || !cfg.calendars.is_empty(), ical: legacy || !cfg.calendars.is_empty(), ..Default::default() };
    if !st.connected {
        crate::alarms::set_calendar(super::test_meeting(vec![]));
        rd.cache.clear();
        store::save_cache(&rd.cache);
        return st;
    }
    // An unusable old address may have made alarms: never run a full prune while it exists.
    let (mut parts, mut complete, mut dirty, mut dropped) = (vec![], !legacy, false, Vec::<String>::new());
    if api_on {
        match tauri::async_runtime::block_on(crate::gcal::list_events(app)) {
            Ok(ev) => {
                dropped.extend(rd.cache.get(API).map(|o| missing(o, &ev)).unwrap_or_default());
                rd.cache.insert(API.into(), ev.clone());
                parts.push(ev);
                (st.ok, st.via, dirty) = (true, "api", true);
            }
            Err(e) => {
                st.error = e;
                st.retry = true;
                match rd.cache.get(API) {
                    Some(c) => parts.push(c.clone()),
                    None => complete = false,
                }
            }
        }
    } else if api_cached {
        parts.push(rd.cache[API].clone());
        complete = false; // a source we cannot read now: no full prune
    }
    for e in &cfg.calendars {
        let url = store::get_url(&e.id);
        let masked = url.as_deref().map(super::link::mask).unwrap_or_default();
        let res = url.ok_or_else(|| "The saved link is missing. Remove the calendar and connect it again.".to_string()).and_then(|u| feed::fetch(http, &u)).map(|t| ical::upcoming(&t));
        let ok = res.is_ok();
        match res {
            Ok(ev) => {
                dropped.extend(rd.cache.get(&e.id).map(|o| missing(o, &ev)).unwrap_or_default());
                rd.cache.insert(e.id.clone(), ev.clone());
                rd.synced.insert(e.id.clone(), crate::alarms::now_ms());
                parts.push(ev);
                st.ok = true;
                if st.via.is_empty() {
                    st.via = "ical";
                }
                dirty = true;
            }
            Err(er) => {
                (st.error, st.retry) = (er, true);
                match rd.cache.get(&e.id) {
                    Some(c) => parts.push(c.clone()),
                    None => complete = false,
                }
            }
        }
        st.list.push(CalInfo { id: e.id.clone(), name: e.name.clone(), provider: e.provider.clone(), masked, last_sync: rd.synced.get(&e.id).copied().unwrap_or(0), ok });
    }
    if legacy {
        // An old address that could not be moved: shown as a failed calendar, removable (calink_remove "legacy"). No fast retry: it needs the owner.
        st.list.push(CalInfo { id: "legacy".into(), name: "Calendar".into(), provider: "other".into(), masked: String::new(), last_sync: 0, ok: false });
    }
    // Sources that are gone (a removed calendar, a Google logout): their cached events leave.
    let gone: Vec<String> = rd.cache.keys().filter(|k| if k.as_str() == API { logged_out && !api_on } else { !cfg.calendars.iter().any(|e| &e.id == *k) }).cloned().collect();
    dropped.extend(gone.iter().filter_map(|k| rd.cache.remove(k)).flatten().map(|e| e.id));
    if dirty || !gone.is_empty() {
        store::save_cache(&rd.cache);
    }
    let events = super::test_meeting(merge(parts));
    st.events = events.len();
    if complete {
        crate::alarms::set_calendar(events); // the full replace also drops every alarm whose event left
    } else {
        // Some source is unreadable: add and update only, and remove just the alarms of events that are really gone
        // (not an id that another source still has: that alarm keeps its stage).
        dropped = really_gone(dropped, &events);
        if !dropped.is_empty() {
            crate::alarms::remove_events(&dropped);
        }
        crate::alarms::set_calendar_partial(events);
    }
    st
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(title: &str, at: i64) -> CalEvent {
        CalEvent { id: format!("{title}{at}"), title: title.into(), at, link: String::new() }
    }

    #[test]
    fn google_logout_keeps_an_event_the_ical_feed_still_has() {
        let (g, only) = (ev("Standup", 5), ev("Lunch", 9));
        let now = vec![ev("Standup", 5)]; // the iCal feed still has Standup
        assert_eq!(really_gone(vec![g.id.clone(), only.id.clone()], &now), vec![only.id]);
    }

    #[test]
    fn missing_lists_only_events_that_left() {
        let (a, b) = (ev("A", 1), ev("B", 2));
        assert_eq!(missing(&[a.clone(), b.clone()], std::slice::from_ref(&a)), vec![b.id.clone()]);
        assert!(missing(std::slice::from_ref(&a), &[a.clone(), b]).is_empty());
    }

    #[test]
    fn the_same_meeting_is_kept_once() {
        let m = merge(vec![vec![ev("Standup", 5), ev("Lunch", 9)], vec![ev("Standup", 5), ev("Standup", 6)]]);
        assert_eq!(m.len(), 3);
        assert_eq!(m[0].title, "Standup");
    }
}
