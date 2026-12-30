//! spotify.json: the Client ID and the refresh token. Spotify rotates the token at a refresh, so a token that cannot
//! be written (another program holds the file) stays in memory, wins over the file and is written later.
//! Nothing here formats a token into a message: the errors carry the I/O text only.

use super::Config;
use crate::datafile::{self, Fail};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Store {
    /// The content that is not on disk yet.
    pending: Mutex<Option<Config>>,
    /// Counts the owner's changes (login, logout, another Client ID): an older refresh must not undo them.
    changes: Mutex<u64>,
}

/// The first pause of the retry thread; it doubles up to 30 s. It does not give up: the warning stays until the file
/// takes the content.
const RETRY: Duration = Duration::from_secs(2);

impl Store {
    fn pending(&self) -> MutexGuard<'_, Option<Config>> {
        self.pending.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Err: the file is there but cannot be read, so it must not be saved over. No file or a damaged one reads as empty.
    pub(super) fn load(&self, path: &Path) -> Result<Config, String> {
        let mut pending = self.pending();
        if let Some(cfg) = pending.clone() {
            if write(path, &cfg).is_ok() {
                *pending = None;
            }
            return Ok(cfg);
        }
        match datafile::read_at_start::<Config>(path) {
            Ok(c) => Ok(c.unwrap_or_default()),
            Err(Fail::Held(e)) => Err(format!("The Spotify settings file could not be read. Try again. ({e})")),
            Err(Fail::Damaged(_)) => Ok(Config::default()),
        }
    }

    /// Err: the content is only in memory for now. A newer save, a new login or a logout replaces it.
    pub(super) fn save(&self, path: &Path, cfg: &Config) -> Result<(), String> {
        let mut pending = self.pending();
        let done = write(path, cfg);
        *pending = done.is_err().then(|| cfg.clone());
        done
    }

    fn changes(&self) -> MutexGuard<'_, u64> {
        self.changes.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Take this before a refresh request.
    pub(super) fn mark(&self) -> u64 {
        *self.changes()
    }

    /// Runs `f` when the owner made no change since `mark`; a change cannot come in while it runs.
    pub(super) fn unchanged<R>(&self, mark: u64, f: impl FnOnce() -> R) -> Option<R> {
        let changes = self.changes();
        (*changes == mark).then(f)
    }

    /// A login, a logout or another Client ID. It counts also when the file does not take it yet.
    pub(super) fn replace(&self, path: &Path, cfg: &Config) -> Result<(), String> {
        let mut changes = self.changes();
        *changes += 1;
        self.save(path, cfg)
    }

    /// The content that a refresh answer (a new token, or "" for a dead one) leads to. None: the owner changed the
    /// login since `mark`, so the answer is dropped. A held file does not lose the token: the old one is already dead,
    /// so `before` (read before the request) is used and the content waits in memory.
    pub(super) fn refreshed(&self, path: &Path, mark: u64, before: Config, token: String) -> Option<(Config, Result<(), String>)> {
        let changes = self.changes();
        if *changes != mark {
            return None;
        }
        // A file that is gone or damaged now was not changed by the owner (`mark`): the content of before the request
        // takes the new token. An empty or default login here would drop it, and the old one is already dead.
        let gone = self.pending().is_none() && matches!(datafile::read::<Config>(path), Ok(None) | Err(Fail::Damaged(_)));
        let mut cfg = if gone { before } else { self.load(path).unwrap_or(before) };
        if cfg.refresh_token.is_empty() {
            return None;
        }
        cfg.refresh_token = token;
        let saved = self.save(path, &cfg);
        Some((cfg, saved))
    }

    /// Tries for a short time, for the exit; false: the content is still only in memory.
    pub(super) fn flush_within(&self, path: &Path, limit: Duration) -> bool {
        let until = std::time::Instant::now() + limit;
        loop {
            if self.flush(path) {
                return true;
            }
            if std::time::Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Writes what is in memory; true when nothing is left.
    fn flush(&self, path: &Path) -> bool {
        let mut pending = self.pending();
        if pending.as_ref().is_some_and(|cfg| write(path, cfg).is_ok()) {
            *pending = None;
        }
        pending.is_none()
    }

    /// True while the file has not taken the newest content.
    pub(super) fn waiting(&self) -> bool {
        self.pending().is_some()
    }

    /// Tries again on its own thread until the file takes the content, then calls `saved`.
    pub(super) fn retry_later(self: &Arc<Self>, path: PathBuf, saved: fn()) {
        let store = self.clone();
        std::thread::spawn(move || {
            let mut pause = RETRY;
            while {
                std::thread::sleep(pause);
                !store.flush(&path)
            } {
                pause = (pause * 2).min(Duration::from_secs(30));
            }
            saved();
        });
    }
}

fn write(path: &Path, cfg: &Config) -> Result<(), String> {
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    if matches!(datafile::read::<Config>(path), Err(Fail::Damaged(_))) && !datafile::keep(path) {
        return Err("The damaged Spotify settings file could not be set aside.".into());
    }
    // Through a second file, flushed: a write that stops half way must not damage the login. The second file holds
    // the token and is removed when the write fails.
    datafile::replace(path, &json).map_err(|e| e.to_string())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    fn cfg(token: &str) -> Config {
        Config { client_id: "0".repeat(32), refresh_token: token.into() }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mimi-store-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("spotify.json")
    }

    /// Opens the file with no sharing, as a scanner or a sync program may.
    fn hold(path: &Path) -> std::fs::File {
        std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(path).unwrap()
    }

    fn on_disk(path: &Path) -> String {
        datafile::read::<Config>(path).ok().flatten().unwrap().refresh_token
    }

    #[test]
    fn a_new_token_survives_a_held_file_and_is_written_later() {
        let (store, path) = (Store::default(), temp("held"));
        store.save(&path, &cfg("old-value")).unwrap();
        let held = hold(&path);
        let error = store.save(&path, &cfg("new-value")).unwrap_err();
        assert!(!error.contains("new-value") && !error.contains("old-value"), "no token in an error");
        assert_eq!(store.load(&path).unwrap().refresh_token, "new-value", "memory wins while the file is held");
        assert!(!store.flush(&path));
        drop(held);
        assert_eq!(on_disk(&path), "old-value");
        assert!(store.flush(&path));
        assert_eq!(on_disk(&path), "new-value");
    }

    #[test]
    fn the_next_load_writes_the_token_without_the_thread() {
        let (store, path) = (Store::default(), temp("load"));
        store.save(&path, &cfg("old-value")).unwrap();
        let held = hold(&path);
        assert!(store.save(&path, &cfg("new-value")).is_err());
        drop(held);
        assert_eq!(store.load(&path).unwrap().refresh_token, "new-value");
        assert_eq!(on_disk(&path), "new-value");
    }

    #[test]
    fn a_logout_and_a_new_login_replace_the_waiting_token() {
        let (store, path) = (Store::default(), temp("replace"));
        store.save(&path, &cfg("old-value")).unwrap();
        let held = hold(&path);
        assert!(store.save(&path, &cfg("refreshed")).is_err());
        assert!(store.save(&path, &cfg("")).is_err(), "logout while held");
        assert_eq!(store.load(&path).unwrap().refresh_token, "");
        assert!(store.save(&path, &cfg("second-login")).is_err());
        drop(held);
        assert!(store.flush(&path));
        assert_eq!(on_disk(&path), "second-login");
    }

    #[test]
    fn a_refresh_keeps_its_token_while_the_file_is_held() {
        let (store, path) = (Store::default(), temp("refresh"));
        store.save(&path, &cfg("old-value")).unwrap();
        let (mark, before) = (store.mark(), store.load(&path).unwrap());
        let held = hold(&path);
        let (now, saved) = store.refreshed(&path, mark, before, "rotated".into()).unwrap();
        assert!(saved.is_err() && now.refresh_token == "rotated");
        assert_eq!(store.load(&path).unwrap().refresh_token, "rotated");
        drop(held);
        assert!(store.flush(&path));
        assert_eq!(on_disk(&path), "rotated");
        assert!(!path.with_extension("tmp").exists(), "no token is left in a second file");
    }

    #[test]
    fn a_refresh_does_not_undo_a_logout_or_another_client() {
        for held_after in [false, true] {
            let (store, path) = (Store::default(), temp(if held_after { "undo-held" } else { "undo" }));
            store.save(&path, &cfg("old-value")).unwrap();
            let (mark, before) = (store.mark(), store.load(&path).unwrap());
            // The logout happens while the request runs; after it, another program holds the file.
            store.replace(&path, &cfg("")).unwrap();
            let held = held_after.then(|| hold(&path));
            assert!(store.refreshed(&path, mark, before, "rotated".into()).is_none());
            drop(held);
            assert_eq!(store.load(&path).unwrap().refresh_token, "");
        }
    }

    #[test]
    fn a_new_client_while_a_token_waits_replaces_it() {
        let (store, path) = (Store::default(), temp("client"));
        store.save(&path, &cfg("old-value")).unwrap();
        let held = hold(&path);
        assert!(store.save(&path, &cfg("rotated")).is_err());
        let mut other = store.load(&path).unwrap();
        other.client_id = "1".repeat(32);
        other.refresh_token.clear();
        assert!(store.replace(&path, &other).is_err());
        drop(held);
        let now = store.load(&path).unwrap();
        assert_eq!((now.client_id, now.refresh_token), ("1".repeat(32), String::new()));
    }

    #[test]
    fn the_exit_flush_waits_a_short_time_and_tells_the_truth() {
        let (store, path) = (Store::default(), temp("exit"));
        store.save(&path, &cfg("old-value")).unwrap();
        let held = hold(&path);
        assert!(store.save(&path, &cfg("rotated")).is_err());
        assert!(!store.flush_within(&path, Duration::from_millis(120)), "still held: said, not hidden");
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(held);
        });
        assert!(store.flush_within(&path, Duration::from_secs(5)));
        release.join().unwrap();
        assert_eq!(on_disk(&path), "rotated");
    }

    #[test]
    fn a_refresh_keeps_its_token_when_the_file_is_gone_or_damaged_meanwhile() {
        for (name, text) in [("gone", None), ("damaged", Some("{broken"))] {
            let (store, path) = (Store::default(), temp(name));
            store.save(&path, &cfg("old-value")).unwrap();
            let (mark, before) = (store.mark(), store.load(&path).unwrap());
            // Not a change by the owner: a sync tool or a disk fault, while the request runs.
            match text {
                Some(t) => std::fs::write(&path, t).unwrap(),
                None => std::fs::remove_file(&path).unwrap(),
            }
            let (now, saved) = store.refreshed(&path, mark, before, "rotated".into()).expect(name);
            assert!(saved.is_ok() && now.client_id == "0".repeat(32), "{name}");
            assert_eq!(on_disk(&path), "rotated", "{name}");
            if text.is_some() {
                assert_eq!(std::fs::read_to_string(path.with_extension("json.bak")).unwrap(), "{broken");
            }
        }
    }

    #[test]
    fn a_held_file_without_a_waiting_token_is_an_error() {
        let (store, path) = (Store::default(), temp("plain"));
        store.save(&path, &cfg("old-value")).unwrap();
        let _held = hold(&path);
        assert!(store.load(&path).is_err());
    }
}
