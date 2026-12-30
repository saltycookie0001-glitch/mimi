//! One reading round: the Google login (when on) and every connected calendar, merged into the alarms.
//! Offline or a failing source: its last good events (calendar-cache.json, key "api" for the Google login) are used,
//! so alarms keep ringing. A source with no cache is skipped: the others still update (upsert only, nothing is wiped).

use super::{CalEvent, CalInfo, CalStatus, feed, ical, store};
use crate::events::Emit;
use std::collections::HashMap;
use std::path::Path;

/// Cache key of the Google login.
const API: &str = "api";

pub struct Reader {
    cache: store::Cache,
    /// The saved events were read. Until then no round runs: nothing is pruned or saved over the file.
    loaded: bool,
    /// The sign-out file was applied once in this run (one that cannot be removed must not clear a new login's events each round).
    marker_read: bool,
    /// A logout is applied, but the cache on disk still has the old events.
    unfinished: bool,
    synced: HashMap<String, i64>,
}

impl Reader {
    pub fn new() -> Self {
        Reader { cache: store::Cache::new(), loaded: false, marker_read: false, unfinished: false, synced: HashMap::new() }
    }

    /// False while the cache file cannot be read.
    fn load(&mut self, read: impl FnOnce() -> Option<store::Cache>) -> bool {
        if !self.loaded
            && let Some(cache) = read()
        {
            (self.cache, self.loaded) = (cache, true);
        }
        self.loaded
    }

    /// A logout (now, or one that an earlier run could not finish) drops the old account's events before anything
    /// reads them, also when the owner signed in again meanwhile. Returns their ids.
    fn drop_signed_out(&mut self, marker: Option<&Path>) -> Vec<String> {
        let now = LOGGED_OUT.swap(false, std::sync::atomic::Ordering::SeqCst);
        let left = !self.marker_read && marker.is_some_and(Path::exists);
        self.marker_read = true;
        if !(now || left) {
            return vec![];
        }
        self.unfinished = true;
        self.cache.remove(API).unwrap_or_default().into_iter().map(|e| e.id).collect()
    }

    /// The logout is done once the cache without those events is on disk.
    fn finish_sign_out(&mut self, marker: Option<&Path>, saved: bool) {
        if saved && self.unfinished {
            self.unfinished = false;
            // A logout made during this round keeps the file: the next round applies it.
            if let Some(p) = marker
                && !LOGGED_OUT.load(std::sync::atomic::Ordering::SeqCst)
            {
                let _ = std::fs::remove_file(p);
            }
        }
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

/// The same, kept over a quit: this file stays until the saved events have lost the Google ones.
const SIGNED_OUT: &str = "google-signed-out";

pub fn api_logged_out() {
    sign_out(store::file(SIGNED_OUT).as_deref());
}

fn sign_out(marker: Option<&Path>) {
    LOGGED_OUT.store(true, std::sync::atomic::Ordering::SeqCst);
    if let Some(p) = marker {
        let _ = std::fs::write(p, "");
    }
}

/// The Google login as a source that cannot be read now: expired, or gone with its saved events still here.
/// Some(its saved events, if any): the round is not complete, so no alarm and no dismissed entry is pruned.
fn google_down(state: &str, cache: &store::Cache) -> Option<Option<Vec<CalEvent>>> {
    let saved = cache.get(API).cloned();
    (state == "expired" || (state != "on" && saved.is_some())).then_some(saved)
}

const UNREADABLE: &str = "Some meetings have a time zone or repeat rule that Mimi cannot read.";

/// Ids of an old event list that the new list no longer has (a moved or deleted meeting).
fn missing(old: &[CalEvent], new: &[CalEvent]) -> Vec<String> {
    old.iter().filter(|o| !new.iter().any(|n| n.id == o.id)).map(|o| o.id.clone()).collect()
}

/// An id that a source dropped but another source still has is not gone: its alarm stays as it is.
fn really_gone(mut ids: Vec<String>, events: &[CalEvent]) -> Vec<String> {
    ids.retain(|id| !events.iter().any(|e| &e.id == id));
    ids
}

pub fn read_all(emit: &Emit, http: &reqwest::blocking::Client, rd: &mut Reader) -> CalStatus {
    // A damaged list file is not "no calendars": keep every alarm and try again soon.
    let cfg = match store::load_checked() {
        Ok(c) => c,
        Err(e) => return CalStatus { connected: true, error: e, retry: true, ..Default::default() },
    };
    // Before LOGGED_OUT is taken: a logout made meanwhile is applied once the events are read.
    if !rd.load(store::load_cache) {
        return CalStatus { connected: true, error: "The calendar could not be read.".into(), retry: true, ..Default::default() };
    }
    // Before the state is read: a logout made between the two is applied in the next round, not used up.
    let marker = store::file(SIGNED_OUT);
    let signed_out = rd.drop_signed_out(marker.as_deref());
    let gstate = crate::gcal::state();
    let api_on = gstate == "on";
    let legacy = cfg.legacy_pending(); // the list that was read above: a second read could miss it and drop every alarm
    let api_down = google_down(gstate, &rd.cache); // expired or unreadable: keep what we have
    let mut st = CalStatus { connected: api_on || api_down.is_some() || legacy || !cfg.calendars.is_empty(), ical: legacy || !cfg.calendars.is_empty(), ..Default::default() };
    if !st.connected {
        crate::alarms::set_calendar(super::test_meeting(vec![]));
        rd.cache.clear();
        let saved = store::save_cache(&rd.cache);
        rd.finish_sign_out(marker.as_deref(), saved);
        return st;
    }
    // An unusable old address may have made alarms: never run a full prune while it exists.
    let (mut parts, mut complete, mut dirty, mut dropped) = (vec![], !legacy, false, signed_out);
    if api_on {
        match crate::async_runtime::block_on(crate::gcal::list_events(emit)) {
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
    } else if let Some(saved) = api_down {
        parts.extend(saved);
        complete = false; // a source we cannot read now: no full prune
    }
    let mut unreadable = 0;
    for e in &cfg.calendars {
        let url = store::get_url(&e.id);
        let masked = url.as_deref().map(super::link::mask).unwrap_or_default();
        let res = url.ok_or_else(|| "The saved link is missing. Remove the calendar and connect it again.".to_string()).and_then(|u| feed::fetch(http, &u)).map(|t| {
            unreadable += ical::unreadable(&t);
            ical::upcoming(&t)
        });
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
    let gone: Vec<String> = rd.cache.keys().filter(|k| k.as_str() != API && !cfg.calendars.iter().any(|e| &e.id == *k)).cloned().collect();
    dropped.extend(gone.iter().filter_map(|k| rd.cache.remove(k)).flatten().map(|e| e.id));
    if dirty || !gone.is_empty() || rd.unfinished {
        let saved = store::save_cache(&rd.cache);
        rd.finish_sign_out(marker.as_deref(), saved);
    }
    if unreadable > 0 {
        eprintln!("mimi: calendar: {unreadable} meetings with a time zone or repeat rule that cannot be read");
        if st.error.is_empty() {
            st.error = UNREADABLE.into();
        }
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
    fn an_unread_cache_stops_the_round_and_a_later_read_brings_it() {
        let mut rd = Reader { cache: store::Cache::new(), loaded: false, marker_read: false, unfinished: false, synced: HashMap::new() };
        assert!(!rd.load(|| None));
        let saved = store::Cache::from([(API.to_string(), vec![ev("Standup", 5)])]);
        assert!(rd.load(|| Some(saved)));
        assert_eq!(rd.cache[API].len(), 1);
        assert!(rd.load(|| panic!("read once")));
    }

    #[test]
    fn a_google_logout_is_kept_over_a_quit() {
        let marker = std::env::temp_dir().join(format!("mimi-signed-out-{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        let next_run = || {
            let mut rd = Reader::new();
            rd.load(|| Some(store::Cache::from([(API.to_string(), vec![ev("Old account", 5)]), ("abc".to_string(), vec![ev("Feed", 6)])])));
            rd
        };
        sign_out(Some(&marker));
        LOGGED_OUT.store(false, std::sync::atomic::Ordering::SeqCst); // the quit
        let mut rd = next_run();
        assert_eq!(rd.drop_signed_out(Some(&marker)), vec![ev("Old account", 5).id]);
        assert!(!rd.cache.contains_key(API) && rd.cache.len() == 1);
        rd.finish_sign_out(Some(&marker), false);
        assert!(marker.exists(), "the cache is not saved yet");
        // A marker that stays is applied once: it must not clear what a new login brings.
        rd.cache.insert(API.to_string(), vec![ev("New account", 7)]);
        assert!(rd.drop_signed_out(Some(&marker)).is_empty() && rd.cache.contains_key(API));
        LOGGED_OUT.store(true, std::sync::atomic::Ordering::SeqCst); // signed out again during the round
        rd.unfinished = true;
        rd.finish_sign_out(Some(&marker), true);
        assert!(marker.exists(), "the newer logout is not applied yet");
        LOGGED_OUT.store(false, std::sync::atomic::Ordering::SeqCst);
        rd.unfinished = true;
        rd.finish_sign_out(Some(&marker), true);
        assert!(!marker.exists());
        assert!(next_run().drop_signed_out(Some(&marker)).is_empty());
    }

    /// An expired login with no saved events must not look like "no calendar": that would drop every alarm.
    #[test]
    fn an_expired_login_keeps_the_round_partial() {
        let (none, saved) = (store::Cache::new(), store::Cache::from([(API.to_string(), vec![ev("Standup", 5)])]));
        assert_eq!(google_down("expired", &none), Some(None));
        assert_eq!(google_down("expired", &saved), Some(Some(vec![ev("Standup", 5)])));
        assert_eq!(google_down("off", &saved), Some(Some(vec![ev("Standup", 5)])), "unreadable login: keep them");
        assert_eq!(google_down("off", &none), None, "logged out: a full round");
        assert_eq!(google_down("on", &saved), None);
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
