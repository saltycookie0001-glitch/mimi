//! The Kiln (grow.json): every finished focus session counts, and a few sessions fire a clay piece. A piece is a look for Mimi.
//! The counter only goes up. focus.rs calls `bump` where it counts a star and `init` once at start (the old history is imported once).
//! A damaged file is salvaged (what can be read stays), the last good copy is grow.json.bak, a file of a newer version is never rewritten.
//! Lock order: the focus lock first, then the grow lock. Nothing in this file takes the focus lock.

use crate::datafile::Saver;
use crate::events::{Emit, send};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[derive(Deserialize)]
struct Piece {
    id: String,
    kind: String,
    at: u32,
}

/// The one piece table (src/grow-pieces.json, the page reads the same file). To add a piece later: add a row and its art and words.
fn table() -> &'static [Piece] {
    static T: OnceLock<Vec<Piece>> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("../assets/grow-pieces.json")).unwrap_or_default())
}

/// A look can never need more sessions than this; it also keeps a damaged file from showing nonsense.
const MAX_SESSIONS: u32 = 1_000_000;

/// What she wears: at most one piece of each kind (one field per kind, so two hats cannot be stored).
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Worn {
    hat: Option<String>,
    glaze: Option<String>,
    tint: Option<String>,
    mood: Option<String>,
}

impl Worn {
    fn slot(&mut self, kind: &str) -> Option<&mut Option<String>> {
        match kind {
            "hat" => Some(&mut self.hat),
            "glaze" => Some(&mut self.glaze),
            "tint" => Some(&mut self.tint),
            "mood" => Some(&mut self.mood),
            _ => None,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Data {
    v: u32,
    sessions: u32,
    imported: bool,
    /// The Pieces view says "You already earned {n} pieces." once after the import.
    welcome: bool,
    worn: Worn,
    /// Pieces whose reward scene was shown (or that came with the import). A piece not in this list plays its scene on the next open.
    seen: Vec<String>,
}

const fn blank() -> Data {
    Data { v: 1, sessions: 0, imported: false, welcome: false, worn: Worn { hat: None, glaze: None, tint: None, mood: None }, seen: Vec::new() }
}

impl Default for Data {
    fn default() -> Self {
        blank()
    }
}

static DATA: Mutex<Data> = Mutex::new(blank());
static PATH: OnceLock<PathBuf> = OnceLock::new();
#[path = "grow_file.rs"]
mod file;
#[cfg(test)]
use file::save_to;
use file::{OK, UNREADABLE, settle, start, write_text};

static SAVER: Saver = Saver::new("grow-save", write_text);

static MODE: AtomicU8 = AtomicU8::new(OK);

#[derive(Clone, Serialize)]
pub struct Status {
    sessions: u32,
    welcome: bool,
    worn: Worn,
    seen: Vec<String>,
    new_piece: Option<String>,
}

fn lock() -> std::sync::MutexGuard<'static, Data> {
    DATA.lock().unwrap_or_else(|e| e.into_inner())
}

fn status(d: &Data, new_piece: Option<String>) -> Status {
    Status { sessions: d.sessions, welcome: d.welcome, worn: d.worn.clone(), seen: d.seen.clone(), new_piece }
}

fn known(id: &str) -> Option<&'static Piece> {
    table().iter().find(|p| p.id == id)
}

/// Makes any loaded data safe: unknown pieces go, a worn piece must be earned and sit in its own kind slot, the counter stays in range.
fn clean(d: &mut Data) {
    d.v = 1;
    d.sessions = d.sessions.min(MAX_SESSIONS);
    let n = d.sessions;
    for (slot, kind) in [(&mut d.worn.hat, "hat"), (&mut d.worn.glaze, "glaze"), (&mut d.worn.tint, "tint"), (&mut d.worn.mood, "mood")] {
        if !slot.as_deref().is_some_and(|i| known(i).is_some_and(|p| p.kind == kind && p.at <= n)) {
            *slot = None;
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for id in std::mem::take(&mut d.seen) {
        if known(&id).is_some_and(|p| p.at <= n) && !seen.contains(&id) {
            seen.push(id);
        }
    }
    d.seen = seen;
}

/// The first start with this version: nobody starts at zero. A best streak of N proves N finished sessions (the day list is trimmed), so the count is the larger of the two.
/// Runs once (`imported`). Every piece it grants counts as seen: no reward scene for them.
fn import(d: &mut Data, days_done: u32, best: u32) {
    if d.imported {
        return;
    }
    d.sessions = d.sessions.max(days_done.max(best)).min(MAX_SESSIONS);
    d.imported = true;
    let n = d.sessions;
    let mut added = false;
    for p in table().iter().filter(|p| p.at <= n) {
        if !d.seen.contains(&p.id) {
            d.seen.push(p.id.clone());
            added = true;
        }
    }
    d.welcome = d.welcome || added; // a salvaged file that already knew its pieces gets no welcome line
}

/// One more finished session. Returns the piece it fires, if any.
fn count_one(d: &mut Data) -> Option<String> {
    if d.sessions >= MAX_SESSIONS {
        return None;
    }
    d.sessions += 1;
    table().iter().find(|p| p.at == d.sessions).map(|p| p.id.clone())
}

/// Wear a piece, or take it off when it is already worn. Only earned, known pieces; the kind decides the slot.
fn wear(d: &mut Data, id: &str) -> Result<(), String> {
    let p = known(id).ok_or("Unknown piece.")?;
    if p.at > d.sessions {
        return Err("That piece is not earned yet.".into());
    }
    let slot = d.worn.slot(&p.kind).ok_or("Unknown piece.")?;
    *slot = if slot.as_deref() == Some(id) { None } else { Some(id.to_string()) };
    Ok(())
}

fn mark_seen(d: &mut Data, ids: &[String]) {
    for id in ids {
        if known(id).is_some_and(|p| p.at <= d.sessions) && !d.seen.contains(id) {
            d.seen.push(id.clone());
        }
    }
}

/// Hands the data to the writer (call write() when the lock is gone). An unreadable file is not written: retry() looks again.
fn save(d: &mut Data) {
    if let Some(path) = PATH.get() {
        let mode = settle(path, d, MODE.load(Ordering::SeqCst));
        MODE.store(mode, Ordering::SeqCst);
        if mode == UNREADABLE && kept_here(d) {
            SAVER.hold();
        }
        if mode == OK
            && let Ok(text) = serde_json::to_string(d)
        {
            SAVER.put(path, text);
        }
    }
}

pub(crate) fn write() {
    SAVER.flush();
}

/// The focus clock calls this: a file that was unreadable is read again and written, with no new command.
pub(crate) fn retry(emit: &Emit) {
    // Probed without the lock: a file that is still held is left for the next round.
    if MODE.load(Ordering::SeqCst) != UNREADABLE || PATH.get().is_none_or(|p| std::fs::read(p).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound)) {
        return;
    }
    let mut d = lock();
    save(&mut d);
    if MODE.load(Ordering::SeqCst) == OK {
        send(emit, "grow-update", &status(&d, None));
    }
    drop(d);
    write();
}

/// While the file is unreadable, memory holds only what happened since the start: blank means nothing to lose.
fn kept_here(d: &Data) -> bool {
    d.sessions > 0 || d.worn != Worn::default()
}

/// Without waiting for the data lock: true while something may not be on disk.
pub(crate) fn waiting() -> bool {
    SAVER.waiting() || MODE.load(Ordering::SeqCst) == UNREADABLE && DATA.try_lock().ok().is_none_or(|d| kept_here(&d))
}

/// At exit: what is not on disk is tried again until it is written or `limit` has passed. false: something of this run
/// is lost.
pub fn flush_pending(limit: Duration) -> bool {
    crate::datafile::repeat(limit, || {
        let held = {
            let mut d = lock();
            let changed = MODE.load(Ordering::SeqCst) == UNREADABLE && kept_here(&d);
            if changed {
                save(&mut d);
            }
            changed && MODE.load(Ordering::SeqCst) == UNREADABLE
        };
        SAVER.flush_within(Duration::ZERO) && !held
    })
}

/// Called once from focus::spawn (history: finished days and best streak, or None when focus.json could not be read: no import then),
/// after focus.json is loaded and BEFORE the late-session star of that start is counted
/// (that star calls `bump`; counting it here too would count it twice).
pub fn init(dir: &Path, history: Option<(u32, u32)>) {
    let path = dir.join("grow.json");
    let l = start(&path, history);
    MODE.store(l.mode, Ordering::SeqCst);
    let _ = PATH.set(path);
    let mut d = l.d;
    save(&mut d);
    *lock() = d;
    write();
}

/// A session was counted in focus.rs (call it while holding the focus lock: focus first, grow second). focus.rs writes afterwards.
pub fn bump(emit: &Emit) {
    let mut d = lock();
    let piece = count_one(&mut d);
    save(&mut d);
    send(emit, "grow-update", &status(&d, piece));
}
pub fn grow_status() -> Status {
    status(&lock(), None)
}
pub fn grow_wear(id: String) -> Result<Status, String> {
    let mut d = lock();
    wear(&mut d, &id)?;
    save(&mut d);
    let out = status(&d, None);
    drop(d);
    crate::focus::write_soon();
    Ok(out)
}

/// The page played the reward scene for these pieces.
pub fn grow_seen(ids: Vec<String>) -> Status {
    let mut d = lock();
    mark_seen(&mut d, &ids);
    save(&mut d);
    let out = status(&d, None);
    drop(d);
    crate::focus::write_soon();
    out
}

/// The Pieces view showed the "you already earned" line.
pub fn grow_welcome_done() -> Status {
    let mut d = lock();
    d.welcome = false;
    save(&mut d);
    let out = status(&d, None);
    drop(d);
    crate::focus::write_soon();
    out
}

/// For the focus.rs test: the counter, read without a command.
#[cfg(test)]
pub fn test_sessions() -> u32 {
    lock().sessions
}

#[cfg(test)]
pub fn test_set_sessions(n: u32) {
    lock().sessions = n;
}

#[cfg(test)]
#[path = "grow_file_tests.rs"]
mod file_tests;
#[cfg(test)]
#[path = "grow_tests.rs"]
mod tests;
