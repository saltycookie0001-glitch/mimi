//! Mimi's backend without Tauri (the native Rust port). Copied from mimi-1.2/src-tauri/src.
//! The caller passes the config folder and an [`events::Emit`] callback; the core never looks up the app's data folder itself.

// Dev-only test hooks read an environment variable. Release builds drop the call and its name
// (cargo build --features testhooks keeps them for CDP checks).
#[cfg(any(debug_assertions, feature = "testhooks"))]
macro_rules! hook {
    ($n:literal) => {
        std::env::var($n).ok()
    };
}
#[cfg(not(any(debug_assertions, feature = "testhooks")))]
macro_rules! hook {
    ($n:literal) => {
        None::<String>
    };
}

/// Runs a save with a time limit: a lock or a disk that does not answer must not hold the exit. false: it failed or
/// did not end in time (its thread stays; the process ends soon).
pub fn within(limit: std::time::Duration, save: impl FnOnce() -> bool + Send + 'static) -> bool {
    let (tx, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(save());
    });
    done.recv_timeout(limit).unwrap_or(false)
}

/// One exit save; it gets the end of the one limit.
type Save = Box<dyn FnOnce(std::time::Instant) -> bool + Send>;

/// At exit: a last save of the "Start with Windows" choice, alarms, focus, the Kiln and the stats, all at once and
/// against ONE limit. A save that did not work is repeated until then. Returns the names of the stores whose data is
/// not on disk (empty: all is saved). A store with nothing to write is not started.
/// Shelf, to-do and Spotify have their own calls (shelf::flush_pending, todo::today_flush, spotify::flush_pending).
pub fn flush_failed(limit: std::time::Duration) -> Vec<&'static str> {
    use std::time::{Duration, Instant};
    fn left(until: Instant) -> Duration {
        until.saturating_duration_since(Instant::now())
    }
    let mut chains: Vec<Vec<(&'static str, Save)>> = Vec::new();
    if installdir::waiting() {
        chains.push(vec![("autostart choice", Box::new(|until| datafile::repeat(left(until), installdir::flush_choice)) as Save)]);
    }
    if alarms::unsaved() {
        chains.push(vec![("alarms", Box::new(|until| alarms::flush_pending(left(until))) as Save)]);
    }
    // One chain: focus.json before grow.json (a star is on disk before the Kiln counts it).
    let mut kiln: Vec<(&'static str, Save)> = Vec::new();
    let grow_waits = grow::waiting();
    if focus::waiting() {
        // A focus file that stays held must leave the Kiln a moment.
        let spare = Duration::from_millis(if grow_waits { 300 } else { 0 });
        kiln.push(("focus", Box::new(move |until| focus::flush_pending(left(until).saturating_sub(spare)))));
    }
    if grow_waits {
        kiln.push(("kiln", Box::new(|until| grow::flush_pending(left(until)))));
    }
    if !kiln.is_empty() {
        chains.push(kiln);
    }
    if stats::waiting() {
        chains.push(vec![("stats", Box::new(|until| stats::flush_pending(left(until))) as Save)]);
    }
    exit_saves(limit, chains)
}

/// flush_failed() as a yes or no. false: something is not on disk.
pub fn flush_data(limit: std::time::Duration) -> bool {
    flush_failed(limit).is_empty()
}

/// Each chain runs on its own thread, its saves in order. A save that fails or has not answered at the limit is named
/// (its thread stays; the process ends soon).
fn exit_saves(limit: std::time::Duration, chains: Vec<Vec<(&'static str, Save)>>) -> Vec<&'static str> {
    let until = std::time::Instant::now() + limit;
    let (tx, done) = std::sync::mpsc::channel();
    let mut open = Vec::new();
    for chain in chains {
        open.extend(chain.iter().map(|(name, _)| *name));
        let tx = tx.clone();
        std::thread::spawn(move || {
            for (name, save) in chain {
                let _ = tx.send((name, save(until)));
            }
        });
    }
    drop(tx);
    let mut failed = Vec::new();
    while !open.is_empty() {
        let Ok((name, ok)) = done.recv_timeout(until.saturating_duration_since(std::time::Instant::now())) else { break };
        open.retain(|n| *n != name);
        if !ok {
            failed.push(name);
        }
    }
    failed.extend(open);
    failed
}

pub mod activity;
pub mod alarms;
pub mod ask;
pub mod async_runtime;
pub mod audio;
pub mod boost;
pub mod breaks;
pub mod calendar;
pub mod clipboard;
pub mod convert;
pub mod convert_setup;
mod datafile;
pub mod events;
pub mod focus;
pub mod gcal;
pub mod greeting;
pub mod grow;
pub mod host;
pub mod installdir;
pub mod lang;
pub mod lyrics;
pub mod media;
pub mod meeting;
pub mod pcstate;
pub mod shelf;
pub mod sleep;
pub mod spotify;
pub mod stats;
pub mod status;
pub mod sysmon;
pub mod system;
pub mod todo;
pub mod tour;
pub mod update_sched;
pub mod weather;
pub mod whatsnew;

#[cfg(test)]
mod exit_tests {
    use super::{Save, exit_saves};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    #[test]
    fn a_save_that_hangs_does_not_hold_the_exit() {
        let (_never, wait) = mpsc::channel::<()>();
        assert!(!super::within(Duration::from_millis(50), move || wait.recv().is_ok()));
        assert!(super::within(Duration::from_secs(5), || true));
    }

    /// A store that takes 600 ms has the whole limit, not a share of it.
    #[test]
    fn a_slow_store_still_saves() {
        let slow: Save = Box::new(|_| {
            std::thread::sleep(Duration::from_millis(600)); // the injected fault
            true
        });
        assert!(exit_saves(Duration::from_millis(1500), vec![vec![("alarms", slow)]]).is_empty());
    }

    #[test]
    fn a_store_that_fails_or_hangs_is_named_and_the_others_save() {
        let (_never, wait) = mpsc::channel::<()>();
        let hung: Save = Box::new(move |_| wait.recv().is_ok());
        let order = Arc::new(Mutex::new(Vec::new()));
        let (first, second) = (order.clone(), order.clone());
        let focus: Save = Box::new(move |_| {
            first.lock().unwrap().push("focus");
            false
        });
        let kiln: Save = Box::new(move |_| {
            second.lock().unwrap().push("kiln");
            true
        });
        let failed = exit_saves(Duration::from_millis(1500), vec![vec![("alarms", hung)], vec![("focus", focus), ("kiln", kiln)]]);
        assert_eq!(failed, ["focus", "alarms"]);
        assert_eq!(*order.lock().unwrap(), ["focus", "kiln"]);
    }
}
