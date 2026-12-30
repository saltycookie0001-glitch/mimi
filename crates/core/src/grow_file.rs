//! grow.json on disk: load (with salvage and the last good copy), the one import, save and the retry of an unreadable file. Split from grow.rs to keep both short.

use super::{Data, MAX_SESSIONS, clean, import};
use std::path::Path;

/// How the file stands: OK (write it), UNREADABLE (could not be read now: do not write over it, look again at the next save), NEWER (a later Mimi wrote it: never rewrite it).
pub(super) const OK: u8 = 0;
pub(super) const UNREADABLE: u8 = 1;
pub(super) const NEWER: u8 = 2;
/// What a damaged file still said for sure: a worn slot that was readable (null means taken off), and the seen list when it was readable.
#[derive(Default)]
pub(super) struct Known {
    worn: [bool; 4],
    seen: bool,
}

/// The salvaged file joins its last good copy. The counter is the larger one. A worn slot or the seen list that the damaged file could still be read for stays as it said
/// (a look that was taken off stays off, a reward that was not seen stays unseen); only what it lost comes back from the copy.
pub(super) fn merge_bak(mut a: Data, k: &Known, b: Data) -> Data {
    a.sessions = a.sessions.max(b.sessions);
    a.imported |= b.imported;
    a.welcome |= b.welcome;
    let mut b = b;
    for (i, kind) in ["hat", "glaze", "tint", "mood"].into_iter().enumerate() {
        if !k.worn[i]
            && let (Some(to), Some(from)) = (a.worn.slot(kind), b.worn.slot(kind))
        {
            *to = from.take();
        }
    }
    if !k.seen {
        a.seen = b.seen;
    }
    a
}

/// A start that could not read the file kept only what happened since (new sessions, looks worn now): it joins the file now that it can be read. The counters add up.
pub(super) fn joined(mut mem: Data, disk: Data) -> Data {
    mem.sessions = mem.sessions.saturating_add(disk.sessions).min(MAX_SESSIONS);
    mem.imported |= disk.imported;
    mem.welcome |= disk.welcome;
    mem.worn.hat = mem.worn.hat.or(disk.worn.hat);
    mem.worn.glaze = mem.worn.glaze.or(disk.worn.glaze);
    mem.worn.tint = mem.worn.tint.or(disk.worn.tint);
    mem.worn.mood = mem.worn.mood.or(disk.worn.mood);
    for id in disk.seen {
        if !mem.seen.contains(&id) {
            mem.seen.push(id);
        }
    }
    mem
}

/// What can still be read of a damaged file: from valid JSON with a wrong field, each field that has the right type; from broken text, the number after "sessions".
pub(super) fn salvage(text: &str) -> Option<(Data, Known)> {
    let mut d = Data::default();
    let mut k = Known::default();
    let mut found = false;
    if let Ok(serde_json::Value::Object(m)) = serde_json::from_str(text) {
        if let Some(n) = m.get("sessions").and_then(|v| v.as_u64()) {
            d.sessions = n.min(u64::from(MAX_SESSIONS)) as u32;
            found = true;
        }
        for (k, v) in [("imported", &mut d.imported), ("welcome", &mut d.welcome)] {
            if let Some(b) = m.get(k).and_then(|v| v.as_bool()) {
                *v = b;
            }
        }
        if let Some(serde_json::Value::Object(w)) = m.get("worn") {
            for (i, kind) in ["hat", "glaze", "tint", "mood"].into_iter().enumerate() {
                match w.get(kind) {
                    Some(serde_json::Value::String(s)) => {
                        if let Some(slot) = d.worn.slot(kind) {
                            *slot = Some(s.clone());
                        }
                        k.worn[i] = true;
                        found = true;
                    }
                    Some(serde_json::Value::Null) => k.worn[i] = true, // taken off: that is an answer too
                    _ => {}
                }
            }
        }
        if let Some(a) = m.get("seen").and_then(|v| v.as_array()) {
            d.seen = a.iter().filter_map(|v| v.as_str().map(String::from)).collect();
            k.seen = true;
            found |= !d.seen.is_empty();
        }
    } else if let Some(i) = text.find("\"sessions\"") {
        let digits: String = text[i + 10..].chars().skip_while(|c| !c.is_ascii_digit() && *c != '"' && *c != ',' && *c != '}').take_while(char::is_ascii_digit).collect();
        if let Ok(n) = digits.parse::<u64>() {
            d.sessions = n.min(u64::from(MAX_SESSIONS)) as u32;
            found = true;
        }
    }
    found.then_some((d, k))
}

/// The file as bytes (a damaged file may not be UTF-8). Ok(None): missing. Err: cannot be read, even after one more try (OneDrive or a scanner may hold it).
pub(super) fn read(path: &Path) -> Result<Option<String>, ()> {
    for attempt in 0..2 {
        match std::fs::read(path) {
            Ok(b) => return Ok(Some(String::from_utf8_lossy(&b).into_owned())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) if attempt == 0 => std::thread::sleep(std::time::Duration::from_millis(200)),
            Err(_) => {}
        }
    }
    Err(())
}

pub(super) struct Loaded {
    pub(super) d: Data,
    pub(super) mode: u8,
}

pub(super) fn newer(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text).ok().and_then(|v| v.get("v").and_then(|x| x.as_u64())).is_some_and(|v| v > 1)
}

/// Missing file: the last good copy (grow.json.bak) or a fresh start. Damaged file: kept as grow.json.bad, what can be read is kept, joined with the backup.
/// Unreadable file: a fresh start in memory and nothing is written (the next save looks again). A file from a newer Mimi is read but never rewritten.
pub(super) fn load(path: &Path) -> Loaded {
    let bak = path.with_extension("json.bak");
    let from_bak = || read(&bak).ok().flatten().and_then(|t| serde_json::from_str::<Data>(&t).ok()).filter(|b| b.v <= 1);
    let (mut d, mode) = match read(path) {
        Err(()) => return Loaded { d: Data::default(), mode: UNREADABLE },
        Ok(None) => (from_bak().unwrap_or_default(), OK),
        Ok(Some(text)) => match serde_json::from_str::<Data>(&text) {
            Ok(d) => {
                let mode = if d.v > 1 { NEWER } else { OK };
                (d, mode)
            }
            Err(_) if newer(&text) => (salvage(&text).unwrap_or_default().0, NEWER),
            Err(_) => {
                // The damaged file is the only full copy: while it cannot move aside, nothing is written over it.
                // The memory stays blank, so that the later join counts no session twice.
                if std::fs::rename(path, path.with_extension("json.bad")).is_err() {
                    return Loaded { d: Data::default(), mode: UNREADABLE };
                }
                let (d, k) = salvage(&text).unwrap_or_default();
                (from_bak().map_or(d.clone(), |b| merge_bak(d, &k, b)), OK)
            }
        },
    };
    clean(&mut d);
    Loaded { d, mode }
}

/// Load, then the one import (only when the focus history could be read: None means it could not, and the import waits for the next start).
pub(super) fn start(path: &Path, history: Option<(u32, u32)>) -> Loaded {
    let mut l = load(path);
    if l.mode != UNREADABLE // an unreadable file: its real counter is unknown, so no import (it would mark pieces seen that the file still holds as new)
        && let Some((days_done, best)) = history
    {
        import(&mut l.d, days_done, best);
    }
    l
}

#[cfg(test)]
pub(super) fn save_to(path: &Path, d: &Data) -> bool {
    serde_json::to_string(d).ok().is_some_and(|t| write_text(path, &t).is_ok())
}

/// Temp file, then rename (as focus.rs does): a crash never leaves half a file. The file that is replaced becomes the last good copy (.bak) when it is valid.
pub(super) fn write_text(path: &Path, text: &str) -> std::io::Result<()> {
    if let Ok(old) = std::fs::read(path)
        && serde_json::from_slice::<Data>(&old).is_ok_and(|o| o.v <= 1)
    {
        let (bak, tmp) = (path.with_extension("json.bak"), path.with_extension("json.bak.tmp")); // temp + rename: a crash never leaves half a copy
        let _ = crate::datafile::replace_via(&tmp, &bak, &old);
    }
    crate::datafile::replace(path, text)
}

/// Before a write: an unreadable file is looked at again; when it can be read now, what it holds joins the memory and writing is safe. Returns the mode.
pub(super) fn settle(path: &Path, d: &mut Data, mode: u8) -> u8 {
    // Called under the grow lock: a file that is still held is left at once, without the pause of `read`.
    if mode != UNREADABLE || std::fs::read(path).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound) {
        return mode;
    }
    let l = load(path);
    if l.mode == OK {
        *d = joined(std::mem::take(d), l.d);
        clean(d);
    }
    l.mode
}
