//! alarms.json and focus.json: a file that cannot be loaded is never replaced. A damaged file is kept as .json.bak before anything is written;
//! a file that another program holds is read again, and nothing is written until that works.

use crate::events::{Emit, send};
use serde::de::DeserializeOwned;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

pub enum Fail {
    /// The read failed (locked, no access): the content may be good.
    Held(String),
    /// Read, but not UTF-8 JSON of the right shape.
    Damaged(String),
}

/// Ok(None): no file. One try, no wait: the callers hold their data lock.
pub fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, Fail> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|e| Fail::Damaged(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Fail::Held(e.to_string())),
    }
}

/// The read at start: a held file gets one more try (OneDrive or a scanner may hold it for a moment).
pub fn read_at_start<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, Fail> {
    match read(path) {
        Err(Fail::Held(_)) => {
            std::thread::sleep(std::time::Duration::from_millis(200));
            read(path)
        }
        other => other,
    }
}

/// Temp file, flushed, then rename: the old file stays until the new one is complete.
pub fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    replace_via(&path.with_extension("tmp"), path, text.as_bytes())
}

/// The same with a temp name of the caller.
pub fn replace_via(tmp: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let done = std::fs::File::create(tmp).and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all())).and_then(|()| std::fs::rename(tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    done
}

/// An exit save: repeats one that did not work, every 50 ms, until `limit` has passed (at least one try). true: it worked.
pub fn repeat(limit: Duration, mut save: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + limit;
    loop {
        if save() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The host's callback for the save events (the first caller wins: there is one host).
static HOST: OnceLock<Emit> = OnceLock::new();

pub fn host(emit: &Emit) {
    let _ = HOST.set(emit.clone());
}

// ponytail: 20 tries, about 8 minutes. After that only the next change and the exit try again.
const TRIES: u32 = 20;

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// One data file's writes. put() only stores the text (call it under the data lock, so the order is right);
/// flush() writes it with no data lock. A failed write stays in memory, is told to the host ("<name>-save") and tried again.
pub struct Saver {
    event: &'static str,
    write: fn(&Path, &str) -> std::io::Result<()>,
    next: Mutex<Option<(PathBuf, Arc<str>)>>,
    /// One write at a time, so an older text never lands after a newer one.
    io: Mutex<()>,
    /// A put that no flush has tried yet: the callers' clocks may call flush() as often as they like.
    fresh: AtomicBool,
    failed: AtomicBool,
    retrying: AtomicBool,
}

impl Saver {
    pub const fn new(event: &'static str, write: fn(&Path, &str) -> std::io::Result<()>) -> Self {
        Saver { event, write, next: Mutex::new(None), io: Mutex::new(()), fresh: AtomicBool::new(false), failed: AtomicBool::new(false), retrying: AtomicBool::new(false) }
    }

    pub fn put(&self, path: &Path, text: String) {
        *locked(&self.next) = Some((path.to_path_buf(), text.into()));
        self.fresh.store(true, Ordering::SeqCst);
    }

    /// The file is held or damaged and there is data for it: it lives in memory only, and the host is told. The next
    /// write that works says "ok" again.
    pub fn hold(&self) {
        if !self.failed.swap(true, Ordering::SeqCst) {
            self.tell(false);
        }
    }

    fn tell(&self, ok: bool) {
        if let Some(emit) = HOST.get() {
            send(emit, self.event, &serde_json::json!({ "ok": ok }));
        }
    }

    /// True while the last change is not on disk (a failed write, or a held file).
    pub fn failing(&self) -> bool {
        self.failed.load(Ordering::SeqCst)
    }

    pub fn waiting(&self) -> bool {
        locked(&self.next).is_some()
    }

    fn try_write(&self) -> bool {
        let _one = locked(&self.io);
        let Some((path, text)) = locked(&self.next).clone() else { return true };
        let done = (self.write)(&path, &text);
        if done.is_ok() {
            let mut next = locked(&self.next);
            if next.as_ref().is_some_and(|n| Arc::ptr_eq(&n.1, &text)) {
                *next = None;
            }
        }
        let failed = done.is_err();
        if self.failed.swap(failed, Ordering::SeqCst) != failed {
            if let Err(e) = &done {
                eprintln!("mimi: {} is not saved ({e}); trying again", path.display());
            }
            self.tell(!failed);
        }
        !failed
    }

    /// Writes a new put; on failure a thread tries again, after 1, 2, 4 ... 30 s. Without a new put: nothing.
    pub fn flush(&'static self) {
        if self.fresh.swap(false, Ordering::SeqCst) {
            self.go();
        }
    }

    fn go(&'static self) {
        if self.try_write() || self.retrying.swap(true, Ordering::SeqCst) {
            return;
        }
        std::thread::spawn(move || {
            let mut pause = 1;
            let mut done = false;
            for _ in 0..TRIES {
                std::thread::sleep(Duration::from_secs(pause));
                if self.try_write() {
                    done = true;
                    break;
                }
                pause = (pause * 2).min(30);
            }
            self.retrying.store(false, Ordering::SeqCst);
            // A text put while this thread was ending must not be left without a try.
            if done && self.waiting() {
                self.go();
            }
        });
    }

    /// The last tries, at exit. false: something is still only in memory.
    pub fn flush_within(&self, limit: Duration) -> bool {
        repeat(limit, || self.try_write() && !self.waiting())
    }
}

// ponytail: a later damaged file replaces the older .bak (the app replaced it too). Upgrade: number the copies, as todo_file.rs does.
/// Moves a damaged file to .json.bak. false: it is still in place, so do not write over it.
pub fn keep(path: &Path) -> bool {
    matches!(path.try_exists(), Ok(false)) || std::fs::rename(path, path.with_extension("json.bak")).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn the_exit_flush_waits_for_a_write_in_flight_and_saves_the_newest_text() {
        static WRITTEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
        static BUSY: AtomicBool = AtomicBool::new(false);
        static SAVER: Saver = Saver::new("test-save", |_, text| {
            if text == "old" {
                BUSY.store(true, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(300));
            }
            locked(&WRITTEN).push(text.to_owned());
            Ok(())
        });
        SAVER.put(Path::new("unused.json"), "old".into());
        let writer = std::thread::spawn(|| SAVER.flush());
        while !BUSY.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        SAVER.put(Path::new("unused.json"), "new".into());
        assert!(SAVER.flush_within(Duration::from_secs(2)));
        writer.join().unwrap();
        assert_eq!(*locked(&WRITTEN), ["old", "new"]);
    }

    #[test]
    fn flush_without_a_new_put_does_not_write_again() {
        static TRIED: AtomicUsize = AtomicUsize::new(0);
        static SAVER: Saver = Saver::new("test-save", |_, _| {
            TRIED.fetch_add(1, Ordering::SeqCst);
            Err(std::io::ErrorKind::PermissionDenied.into())
        });
        SAVER.put(Path::new("unused.json"), "x".into());
        for _ in 0..20 {
            SAVER.flush();
        }
        assert_eq!(TRIED.load(Ordering::SeqCst), 1, "the rest is the retry thread's, after its pauses");
    }
}
