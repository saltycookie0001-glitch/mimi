//! Writing index.json. A failed write is remembered and tried again (and once more at exit, `flush_pending`), and it
//! never leads to a deleted picture: expired items leave the list and the disk only after the new list is written.
//! What the exit cannot write into index.json goes to a second file, index.pending.json, for the next start.

use super::{Index, Item, STUCK, UNREAD, dir, emit, items, new_id, present, remove_files, settle, trim, usable, waiting};
use crate::datafile::{self, Fail};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// The last write of the list failed: the file is older than what Mimi shows.
static DIRTY: AtomicBool = AtomicBool::new(false);
/// The retry() thread is running.
static RETRY: AtomicBool = AtomicBool::new(false);
/// The host was told that the list is not saved ("shelf-save" false), and not yet that it is.
static TOLD: AtomicBool = AtomicBool::new(false);
/// The second file was looked at in this run: what it held is in the list, so it may be replaced or removed.
static TAKEN: AtomicBool = AtomicBool::new(false);
const PARKED: &str = "index.pending.json";

/// whole: the full list (a write failed). false: only what was added while index.json could not be read.
/// id: an index.json that has these items says so (`took`).
#[derive(Serialize, Deserialize)]
struct Parked {
    whole: bool,
    #[serde(default)]
    id: String,
    items: Vec<Item>,
}

/// What the second file gave to the list in memory.
struct Side {
    id: String,
    ids: Vec<String>,
    /// It has the full list and index.json is not newer.
    whole: bool,
}

static SIDE: Mutex<Option<Side>> = Mutex::new(None);
/// The id of the second file whose items the list in memory has; every write of index.json records it.
static TOOK: Mutex<String> = Mutex::new(String::new());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A new start: the second file has not been looked at.
pub(super) fn forget_parked() {
    TAKEN.store(false, Ordering::SeqCst);
    *lock(&SIDE) = None;
    lock(&TOOK).clear();
}

/// Adds what the last run parked, once. An item whose file is gone was deleted: it stays out. Err: the second file is
/// there and cannot be read, so index.json must not be written yet.
pub(super) fn unpark(dir: &Path, list: &mut Vec<Item>) -> Result<(), ()> {
    if !TAKEN.load(Ordering::SeqCst) {
        let p = dir.join(PARKED);
        let changed = |f: &Path| std::fs::metadata(f).and_then(|m| m.modified()).ok();
        let newer_index = changed(&p).zip(changed(&dir.join("index.json"))).is_some_and(|(side, index)| side < index);
        match datafile::read::<Parked>(&p) {
            Ok(Some(parked)) => {
                let mut items = usable(parked.items);
                *lock(&SIDE) = Some(Side { id: parked.id.clone(), ids: items.iter().map(|i| i.id.clone()).collect(), whole: parked.whole && !newer_index });
                *lock(&TOOK) = parked.id;
                present(dir, &mut items);
                items.retain(|i| !list.iter().any(|n| n.id == i.id));
                list.extend(items);
            }
            Ok(None) => {}
            Err(Fail::Held(_)) => return Err(()),
            Err(Fail::Damaged(_)) => {
                if !datafile::keep(&p) {
                    return Err(());
                }
            }
        }
        TAKEN.store(true, Ordering::SeqCst);
    }
    Ok(())
}

/// index.json was read: puts its items together with what is in memory.
/// It took the second file's items before: what it no longer has of them was deleted. Else the second file is the
/// newer full list and the index is out of date, or both are kept. Without such a mark a deleted note cannot be told
/// from a new one: it is kept.
pub(super) fn join(list: &mut Vec<Item>, took: &str, mut file: Vec<Item>) {
    match lock(&SIDE).as_ref() {
        Some(s) if !s.id.is_empty() && s.id == took => list.retain(|i| !s.ids.contains(&i.id)),
        Some(s) if s.whole => return,
        _ => {}
    }
    file.retain(|o| !list.iter().any(|n| n.id == o.id));
    list.extend(file);
}

/// At exit: what index.json has not taken goes to the second file.
fn park(dir: &Path, list: &[Item]) {
    let whole = !waiting() || lock(&SIDE).as_ref().is_some_and(|s| s.whole);
    let p = dir.join(PARKED);
    // One that was not read holds older items: it is not replaced.
    if !TAKEN.load(Ordering::SeqCst) && !matches!(p.try_exists(), Ok(false)) {
        return;
    }
    if !whole && list.is_empty() {
        let _ = std::fs::remove_file(&p);
        return;
    }
    let id = new_id();
    let done = serde_json::to_string(&Parked { whole, id: id.clone(), items: list.to_vec() }).map_err(std::io::Error::from).and_then(|t| datafile::replace(&p, &t));
    match done {
        Ok(()) => {
            TAKEN.store(true, Ordering::SeqCst);
            *lock(&TOOK) = id;
        }
        Err(e) => eprintln!("mimi: shelf changes could not be set aside ({e})"),
    }
}

/// After a delete while index.json does not have the list: the second file, when there is one, must not bring the
/// item back if Mimi ends without its exit save.
pub(super) fn repark(dir: &Path, list: &[Item]) {
    if (waiting() || dirty()) && matches!(dir.join(PARKED).try_exists(), Ok(true)) {
        park(dir, list);
    }
}

/// Tells the host when the list stops being saved, and when it is saved again. Once for each.
pub(super) fn say(list: &[Item]) {
    let bad = dirty() || (waiting() && !list.is_empty());
    if TOLD.swap(bad, Ordering::SeqCst) != bad {
        emit("shelf-save", &serde_json::json!({ "ok": !bad }));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SaveState {
    Saved,
    /// The last write failed; it is tried again.
    Failed,
    /// The list could not be read (another program holds it): nothing is written or deleted until it can.
    Held,
}

pub fn save_state() -> SaveState {
    if UNREAD.load(Ordering::SeqCst) || STUCK.load(Ordering::SeqCst) {
        SaveState::Held
    } else if DIRTY.load(Ordering::SeqCst) {
        SaveState::Failed
    } else {
        SaveState::Saved
    }
}

/// The whole list, to a temp file first: the old index stays until the new one is complete.
pub(super) fn save_index(dir: &Path, items: &[Item]) -> std::io::Result<()> {
    let json = serde_json::to_string(&Index { v: 1, took: lock(&TOOK).clone(), items: items.to_vec() })?;
    let tmp = dir.join("index.json.tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(json.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, dir.join("index.json"))
}

/// save_index and what follows from its result. A change of the state is announced once.
pub(super) fn write_index(dir: &Path, list: &[Item]) -> bool {
    let result = save_index(dir, list);
    if let Err(e) = &result {
        eprintln!("mimi: shelf list not written ({e}); trying again");
    }
    let failed = result.is_err();
    if DIRTY.swap(failed, Ordering::SeqCst) != failed {
        emit("shelf", &());
    }
    if failed {
        retry();
    } else if TAKEN.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(dir.join(PARKED)); // index.json has it all
    }
    say(list);
    !failed
}

/// Writes the list without the expired and surplus items; only then their files go. On failure the list is unchanged.
fn try_commit(list: &mut Vec<Item>) -> bool {
    let Ok(d) = dir() else { return false };
    let mut next = list.clone();
    let gone = trim(&mut next, Local::now().timestamp_millis());
    if !write_index(&d, &next) {
        return false;
    }
    *list = next;
    for g in &gone {
        remove_files(&d, g);
    }
    true
}

/// Saves the list and tells the page.
pub(super) fn commit(list: &mut Vec<Item>) {
    if settle(list) {
        try_commit(list);
    } else {
        say(list);
    }
    emit("shelf", &()); // the change shows; when it is not written yet, retry() writes it
}

/// True while a clean-up of expired items should not be started by a reader: retry() has the list.
pub(super) fn dirty() -> bool {
    DIRTY.load(Ordering::SeqCst)
}

/// While the list is held or unwritten, try again: once a second while held, up to every 30 s after a failed write.
/// The thread ends when that worked.
pub(super) fn retry() {
    if !(waiting() || dirty()) || RETRY.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let mut pause = 1;
        loop {
            std::thread::sleep(Duration::from_secs(pause));
            let mut list = items();
            let held = waiting();
            if (held || dirty()) && settle(&mut list) && try_commit(&mut list) {
                emit("shelf", &());
            }
            // Under the list lock: a failure after this finds RETRY false and starts a new thread.
            if !(waiting() || dirty()) {
                RETRY.store(false, Ordering::SeqCst);
                break;
            }
            pause = if waiting() { 1 } else { (pause * 2).min(30) };
        }
    });
}

/// At exit: what is not on disk is tried again until it is written or `limit` has passed. false: something of this run
/// is not on disk.
pub fn flush_pending(limit: Duration) -> bool {
    {
        // First, so that a kill at the limit does not lose it. A write of index.json below removes it again.
        let list = items();
        if (waiting() || dirty())
            && let Ok(d) = dir()
        {
            park(&d, &list);
        }
    }
    crate::datafile::repeat(limit, || {
        let mut list = items();
        if !waiting() && !dirty() {
            return true;
        }
        if !settle(&mut list) {
            return list.is_empty(); // held and nothing new: nothing is lost
        }
        try_commit(&mut list)
    })
}
