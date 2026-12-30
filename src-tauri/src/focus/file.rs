//! focus.json: a file that cannot be loaded is never written over; what was counted meanwhile joins it later.

use super::{Data, KEEP_DAYS, PATH, lock, streak, today};
use crate::datafile::{self, Fail};
use std::path::Path;

/// The file that was held at start joins the sessions counted since. A timer set since wins over the file's.
pub(super) fn merge(mem: &mut Data, mut file: Data) {
    if mem.reset {
        file.days.clear();
        file.best = 0;
    }
    for m in mem.days.drain(..) {
        match file.days.iter_mut().find(|d| d.date == m.date) {
            Some(d) => d.done = d.done.saturating_add(m.done),
            None => file.days.push(m),
        }
    }
    file.days.sort_by(|a, b| a.date.cmp(&b.date));
    let extra = file.days.len().saturating_sub(KEEP_DAYS);
    file.days.drain(..extra);
    file.best = file.best.max(mem.best).max(streak(&file.days, &today()));
    if mem.timed {
        (file.end_at, file.len_min) = (mem.end_at, mem.len_min);
    }
    *mem = file; // the three "held" flags are not in the file: they end here
}

/// The read at start. false: the history is unknown (held or damaged), not empty; nothing is written before settle().
/// A damaged file is moved away only then, so a start with no save finds it again.
pub(super) fn load_file(path: &Path, d: &mut Data) -> bool {
    match datafile::read_at_start::<Data>(path) {
        Ok(found) => {
            if let Some(loaded) = found {
                *d = loaded;
            }
            true
        }
        Err(Fail::Held(e)) => {
            eprintln!("mimi: focus.json cannot be read ({e}); nothing is written until it can");
            d.held = true;
            false
        }
        Err(Fail::Damaged(e)) => {
            eprintln!("mimi: focus.json is damaged ({e}); kept as focus.json.bak at the next save");
            d.held = true;
            false
        }
    }
}

/// Reads again a file that could not be loaded. false: it is still in place, so nothing may be written.
pub(super) fn settle(path: &Path, d: &mut Data) -> bool {
    if !d.held {
        return true;
    }
    match datafile::read::<Data>(path) {
        Ok(Some(file)) => merge(d, file),
        Ok(None) => {}
        Err(Fail::Held(_)) => return false,
        Err(Fail::Damaged(_)) => {
            if !datafile::keep(path) {
                return false;
            }
        }
    }
    (d.held, d.reset, d.timed) = (false, false, false);
    true
}

pub(super) fn save(d: &mut Data) {
    if let Some(path) = PATH.get() {
        save_file(path, d);
    }
}

pub(super) fn save_file(path: &Path, d: &mut Data) {
    if !settle(path, d) {
        d.unsaved = true; // also a damaged file that cannot be moved: the thread tries again
        return;
    }
    let tmp = path.with_extension("tmp");
    let written = serde_json::to_string(d).ok().is_some_and(|t| crate::datafile::write_synced(&tmp, t.as_bytes()).is_ok()) && std::fs::rename(&tmp, path).is_ok();
    d.unsaved = !written;
}

/// The thread's retry. The file is probed without the lock; the merge and the write run under it.
/// A damaged file stays until a save. true: a held history was read now.
pub(super) fn retry() -> bool {
    let (held, unsaved) = {
        let d = lock();
        (d.held, d.unsaved)
    };
    if !held && !unsaved {
        return false;
    }
    let free = match PATH.get().map(|p| datafile::read::<Data>(p)) {
        Some(Ok(Some(_))) => true,
        Some(Ok(None) | Err(Fail::Damaged(_))) => unsaved,
        _ => false,
    };
    if !free {
        return false;
    }
    let mut d = lock();
    save(&mut d);
    held && !d.held
}

/// At exit: one more try for what is not on disk.
pub fn flush() {
    if let Some(path) = PATH.get() {
        flush_file(path, &mut lock());
    }
}

/// Without a change, a held or damaged file is left as it is.
pub(super) fn flush_file(path: &Path, d: &mut Data) {
    if d.unsaved || d.held && (d.reset || d.timed || !d.days.is_empty()) {
        save_file(path, d);
    }
}

pub(super) fn reset_days(path: Option<&Path>, d: &mut Data) {
    if path.is_some_and(|p| !settle(p, d)) {
        d.reset = true;
    }
    d.days.clear();
    d.best = 0;
}

#[cfg(test)]
mod tests {
    use super::super::add_done;
    use super::*;
    use std::path::PathBuf;

    const HISTORY: &str = r#"{"end_at":null,"len_min":25,"days":[{"date":"2026-01-01","done":3}],"best":7}"#;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mimi-focus-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("focus.json")
    }

    #[cfg(windows)]
    fn hold(p: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).share_mode(0).open(p).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn a_write_that_failed_is_done_later() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = temp("unsaved");
        std::fs::write(&p, HISTORY).unwrap();
        let mut d = Data::default();
        assert!(load_file(&p, &mut d));
        let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(&p).unwrap(); // held after a good load
        add_done(&mut d, "2026-01-02");
        save_file(&p, &mut d);
        assert!(d.unsaved);
        drop(lock);
        flush_file(&p, &mut d);
        assert!(!d.unsaved);
        assert!(std::fs::read_to_string(&p).unwrap().contains("2026-01-02"));
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn a_damaged_file_that_cannot_move_is_saved_later() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = temp("stuck");
        std::fs::write(&p, "{broken").unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(&p).unwrap(); // readable, not movable
        let mut d = Data::default();
        load_file(&p, &mut d);
        add_done(&mut d, "2026-12-16");
        save_file(&p, &mut d);
        assert!(d.unsaved);
        drop(lock);
        flush_file(&p, &mut d);
        assert!(std::fs::read_to_string(&p).unwrap().contains("2026-12-16"));
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_file_is_not_overwritten() {
        let p = temp("locked");
        std::fs::write(&p, HISTORY).unwrap();
        let lock = hold(&p);
        let mut d = Data::default();
        assert!(!load_file(&p, &mut d), "a held history is unknown, not empty");
        add_done(&mut d, "2026-12-16");
        save_file(&p, &mut d);
        drop(lock);
        save_file(&p, &mut d);
        let saved = std::fs::read_to_string(&p).unwrap();
        assert!(saved.contains("2026-01-01") && saved.contains("2026-12-16") && saved.contains(r#""best":7"#), "{saved}");
        assert!(!p.with_extension("json.bak").exists());
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn a_reset_while_locked_stays_a_reset() {
        let p = temp("reset");
        std::fs::write(&p, HISTORY).unwrap();
        let lock = hold(&p);
        let mut d = Data::default();
        load_file(&p, &mut d);
        reset_days(Some(&p), &mut d);
        drop(lock);
        save_file(&p, &mut d);
        let saved = std::fs::read_to_string(&p).unwrap();
        assert!(!saved.contains("2026-01-01") && saved.contains(r#""best":0"#), "{saved}");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn a_damaged_file_is_kept_as_bak_before_the_next_save() {
        let p = temp("damaged");
        let old: &[u8] = b"{\"days\":[\xff";
        std::fs::write(&p, old).unwrap();
        let mut d = Data::default();
        assert!(!load_file(&p, &mut d));
        save_file(&p, &mut d);
        assert_eq!(std::fs::read(p.with_extension("json.bak")).unwrap(), old);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn a_timer_touched_while_the_file_was_held_wins() {
        for (timed, want) in [(true, None), (false, Some(5))] {
            let mut mem = Data { len_min: 25, held: true, timed, ..Default::default() };
            merge(&mut mem, Data { end_at: Some(5), len_min: 25, ..Default::default() });
            assert_eq!(mem.end_at, want, "timed {timed}");
        }
    }
}
