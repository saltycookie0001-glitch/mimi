//! todo.json on disk (same rules as grow_file.rs): load with the last good copy, a damaged file kept as .bad, a file from a newer Mimi never rewritten,
//! an unreadable file looked at again at the next save, and a write through a temp file.

use super::{Doc, VERSION, rollover, sanitize};
use chrono::NaiveDate;
use std::path::Path;

/// OK: write it. UNREADABLE: could not be read now (write nothing; look again at the next save). NEWER: a later Mimi wrote it (never rewrite it).
pub(super) const OK: u8 = 0;
pub(super) const UNREADABLE: u8 = 1;
pub(super) const NEWER: u8 = 2;

pub(super) struct Loaded {
    pub(super) doc: Doc,
    pub(super) mode: u8,
    pub(super) note: &'static str,
}

/// The file as text (a damaged file may not be UTF-8). Ok(None): missing. Err: cannot be read, even after one more try (OneDrive or a scanner may hold it).
pub(super) fn read(path: &Path) -> Result<Option<String>, ()> {
    for attempt in 0..2 {
        match std::fs::read(path) {
            Ok(b) => return Ok(Some(String::from_utf8_lossy(&b).into_owned())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) if attempt == 0 => {
                #[cfg(test)]
                PAUSES.with(|p| p.set(p.get() + 1));
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(_) => {}
        }
    }
    Err(())
}

// The pauses of read() on this thread: a test counts them instead of reading a clock.
#[cfg(test)]
thread_local!(pub(super) static PAUSES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });

/// A name for a kept copy that does not replace an earlier one (todo.json.bad, then todo.json.bad.1, .2 ...).
fn unique(p: &Path) -> std::path::PathBuf {
    let mut q = p.to_path_buf();
    for i in 1..1000 {
        if !q.exists() {
            break;
        }
        q = p.with_file_name(format!("{}.{i}", p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
    }
    q
}

fn newer(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text).ok().and_then(|v| v.get("v").and_then(|x| x.as_u64())).is_some_and(|v| v > u64::from(VERSION))
}

/// A readable list of this version (or an older one), or none.
fn valid(text: &str) -> Option<Doc> {
    serde_json::from_str::<Doc>(text).ok().filter(|d| d.v <= VERSION)
}

/// Missing file: the last good copy (todo.json.bak) or a fresh start. Damaged file: kept as todo.json.bad, the copy is used. A file that is valid but had to be repaired:
/// the original is kept as todo.json.bad too. Unreadable: an empty list in memory and nothing is written. A later version: read, never rewritten.
pub(super) fn load(path: &Path, today: NaiveDate) -> Loaded {
    let (bak, bad) = (path.with_extension("json.bak"), path.with_extension("json.bad"));
    // Leftovers of a write that was cut short (a crash, a locked disk). Only the two temp names go: the last good copy (.bak) and the damaged files (.bad) are never touched here,
    // and a temp file is never a source for loading, so nothing readable is lost.
    for tmp in [path.with_extension("json.bak.tmp"), path.with_extension("tmp")] {
        let _ = std::fs::remove_file(tmp);
    }
    let from_bak = || read(&bak).ok().flatten().and_then(|t| valid(&t));
    let mut note = "";
    let (mut doc, mode) = match read(path) {
        Err(()) => return Loaded { doc: Doc::default(), mode: UNREADABLE, note },
        Ok(None) => match from_bak() {
            Some(d) => {
                note = "restored";
                (d, OK)
            }
            None => (Doc::default(), OK),
        },
        Ok(Some(text)) => match serde_json::from_str::<Doc>(&text) {
            Ok(d) if d.v > VERSION => (d, NEWER),
            Ok(mut d) => {
                if sanitize(&mut d, today) > 0 {
                    // Nothing is lost silently: without a copy of the original, nothing is written over it.
                    if std::fs::copy(path, unique(&bad)).is_err() {
                        return Loaded { doc: Doc::default(), mode: UNREADABLE, note };
                    }
                    note = "repaired";
                }
                (d, OK)
            }
            Err(_) if newer(&text) => (Doc::default(), NEWER),
            Err(_) => {
                // The damaged file is the only full copy: while it cannot move aside, nothing is written over it.
                if std::fs::rename(path, unique(&bad)).is_err() {
                    return Loaded { doc: Doc::default(), mode: UNREADABLE, note };
                }
                note = "damaged";
                (from_bak().unwrap_or_default(), OK)
            }
        },
    };
    if mode == OK {
        sanitize(&mut doc, today);
    }
    Loaded { doc, mode, note }
}

/// An unreadable file is looked at again before a write: when it can be read now, its tasks join the list in memory (a task with a taken id gets a new one). Returns the new mode.
pub(super) fn settle(path: &Path, mem: &mut Doc, today: NaiveDate) -> u8 {
    // Called on the UI thread: a file that is still held is left at once, without the pause of `read`.
    if std::fs::read(path).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
        return UNREADABLE;
    }
    let mut l = load(path, today);
    if l.mode != OK {
        return l.mode;
    }
    rollover(&mut l.doc, today); // the file can be from an earlier day, and the list in memory has had its new day already
    mem.tasks.extend(l.doc.tasks); // a file task with the same id as a task in memory gets a new id in sanitize: nothing is dropped
    mem.seq = mem.seq.max(l.doc.seq);
    sanitize(mem, today);
    OK
}

#[cfg(test)]
pub(super) fn save_to(path: &Path, d: &Doc) -> bool {
    serde_json::to_string(d).ok().is_some_and(|t| write_text(path, &t).is_ok())
}

// The writes of this thread: a test sees that a save leaves them to the writer.
#[cfg(test)]
thread_local!(pub(super) static WRITES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });

/// The writer of the list (datafile::Saver). Temp file, flushed, then rename: a crash never leaves half a file. The file
/// that is replaced becomes the last good copy (.bak) when it is valid.
pub(super) fn write_text(path: &Path, text: &str) -> std::io::Result<()> {
    #[cfg(test)]
    WRITES.with(|n| n.set(n.get() + 1));
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // The last good copy is the file as it was before this change of the list. A write that only moves the due watermark (every minute) must not replace it with a copy of itself.
    let tasks_of = |x: &Doc| serde_json::to_string(&x.tasks).unwrap_or_default();
    if let Ok(old) = std::fs::read(path)
        && valid(&String::from_utf8_lossy(&old)).is_some_and(|o| serde_json::from_str::<Doc>(text).is_ok_and(|d| tasks_of(&o) != tasks_of(&d)))
    {
        let (bak, tmp) = (path.with_extension("json.bak"), path.with_extension("json.bak.tmp"));
        let _ = crate::datafile::replace_via(&tmp, &bak, &old); // a failed copy leaves the old .bak as it was
    }
    crate::datafile::replace(path, text)
}
