//! Clipboard history: the last copied texts, to copy again. Privacy rules: memory only (the on/off switch is the one
//! thing on disk), no text in Debug output, events or logs, off until the user turns it on, and a copy that its app
//! marks as private is never read. While off there is no listener thread and no stored item.

mod win;

use crate::events::{Emit, send};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

pub const MAX_ITEMS: usize = 24;
/// A longer text is skipped, not cut. The same limit as `shelf::clip::clipboard_write`, so every item can be copied again.
pub const MAX_CHARS: usize = 20_000;
/// The switch in the config folder: "on" or "off"; no file: off.
const FILE: &str = "clipboard-history";

/// One copied text. The id stays when the item moves to the top.
#[derive(Clone, PartialEq, Eq)]
pub struct Item {
    pub id: u64,
    pub text: String,
}

// By hand: the text must not reach a log through {:?}.
impl std::fmt::Debug for Item {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Item").field("id", &self.id).finish_non_exhaustive()
    }
}

struct History {
    on: bool,
    /// Counts the switches: a listener of an earlier "on" can add nothing.
    session: u64,
    /// The listener thread to end, 0 when there is none yet.
    thread: u32,
    next_id: u64,
    /// Newest first.
    items: Vec<Item>,
}

impl History {
    const fn new() -> Self {
        Self { on: false, session: 0, thread: 0, next_id: 0, items: Vec::new() }
    }

    fn switch(&mut self, on: bool) {
        self.on = on;
        self.session += 1;
        if !on {
            self.items = Vec::new();
        }
    }

    /// true: the list changed.
    fn add(&mut self, session: u64, text: String) -> bool {
        if !self.on || session != self.session || text.trim().is_empty() || text.chars().count() > MAX_CHARS {
            return false;
        }
        if let Some(id) = self.items.iter().find(|i| i.text == text).map(|i| i.id) {
            return self.raise(id);
        }
        self.next_id += 1;
        self.items.insert(0, Item { id: self.next_id, text });
        self.items.truncate(MAX_ITEMS);
        true
    }

    fn raise(&mut self, id: u64) -> bool {
        match self.items.iter().position(|i| i.id == id) {
            Some(at) if at > 0 => {
                self.items[..=at].rotate_right(1);
                true
            }
            _ => false,
        }
    }

    fn remove(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|i| i.id != id);
        self.items.len() != before
    }
}

static STATE: Mutex<History> = Mutex::new(History::new());
/// The config folder and the event callback, set by [`start`].
static HOST: OnceLock<(PathBuf, Emit)> = OnceLock::new();

fn lock(m: &Mutex<History>) -> MutexGuard<'_, History> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The event "clipboard" with no payload: read [`items`] and [`is_on`] again.
fn changed() {
    if let Some((_, emit)) = HOST.get() {
        send(emit, "clipboard", &());
    }
}

fn load(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join(FILE)).is_ok_and(|s| s.trim() == "on")
}

fn save(dir: &Path, on: bool) -> bool {
    std::fs::write(dir.join(FILE), if on { "on" } else { "off" }).is_ok()
}

fn switch(on: bool) {
    let mut s = lock(&STATE);
    if s.on == on {
        return;
    }
    s.switch(on);
    if on {
        let session = s.session;
        std::thread::spawn(move || win::listen(session));
    } else {
        win::quit(std::mem::take(&mut s.thread));
    }
    drop(s);
    changed();
}

/// Call once at start; it listens only when the saved switch is on. Never in a test run: it reads the user's clipboard.
/// Without this call [`set_on`] does nothing, so a test run never listens.
pub fn start(dir: &Path, emit: &Emit) {
    if HOST.set((dir.to_path_buf(), emit.clone())).is_ok() && load(dir) {
        switch(true);
    }
}

/// Switches the history on or off and saves the choice; off also clears the list. false: the choice is not saved
/// (the switch still holds for this run), or [`start`] was not called and nothing happened.
pub fn set_on(on: bool) -> bool {
    let Some((dir, _)) = HOST.get() else { return false };
    switch(on);
    save(dir, on)
}

pub fn is_on() -> bool {
    lock(&STATE).on
}

/// The list, newest first.
pub fn items() -> Vec<Item> {
    lock(&STATE).items.clone()
}

/// Puts the item on the clipboard again and moves it to the top. Waits for a busy clipboard: call off the UI thread.
pub fn copy(id: u64) -> Result<(), String> {
    if copy_with(&STATE, id, crate::shelf::clip::clipboard_write)? {
        changed();
    }
    Ok(())
}

fn copy_with(state: &Mutex<History>, id: u64, write: impl FnOnce(String) -> Result<(), String>) -> Result<bool, String> {
    let text = lock(state).items.iter().find(|i| i.id == id).map(|i| i.text.clone()).ok_or("That item is gone.")?;
    write(text)?; // not under the lock: the listener takes it while the clipboard is open
    Ok(lock(state).raise(id))
}

pub fn remove(id: u64) {
    if lock(&STATE).remove(id) {
        changed();
    }
}

pub fn clear() {
    let had = !std::mem::take(&mut lock(&STATE).items).is_empty();
    if had {
        changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Local values only: the public functions reach the real clipboard.
    fn on() -> History {
        let mut h = History::new();
        h.switch(true);
        h
    }

    fn add(h: &mut History, text: &str) -> bool {
        h.add(h.session, text.into())
    }

    fn texts(h: &History) -> Vec<&str> {
        h.items.iter().map(|i| i.text.as_str()).collect()
    }

    #[test]
    fn newest_first_and_a_known_text_moves_to_the_top() {
        let mut h = on();
        for t in ["a", "b", "c"] {
            assert!(add(&mut h, t));
        }
        assert_eq!(texts(&h), ["c", "b", "a"]);
        let id = h.items[2].id;
        assert!(add(&mut h, "a"));
        assert_eq!(texts(&h), ["a", "c", "b"]);
        assert_eq!(h.items[0].id, id);
        assert!(!add(&mut h, "a"), "already at the top: no change");
        assert!(!add(&mut h, " \r\n"), "nothing to show");
    }

    #[test]
    fn the_25th_item_pushes_out_the_oldest() {
        let mut h = on();
        for n in 0..=MAX_ITEMS {
            add(&mut h, &n.to_string());
        }
        assert_eq!(h.items.len(), 24);
        assert_eq!((texts(&h)[0], texts(&h)[23]), ("24", "1"));
    }

    #[test]
    fn a_text_over_the_limit_is_skipped_not_cut() {
        let mut h = on();
        assert!(!add(&mut h, &"ə".repeat(MAX_CHARS + 1)));
        assert!(h.items.is_empty());
        assert!(add(&mut h, &"ə".repeat(MAX_CHARS)));
        assert_eq!(h.items[0].text.chars().count(), MAX_CHARS);
    }

    #[test]
    fn off_keeps_nothing_and_turning_off_clears() {
        let mut h = History::new();
        assert!(!add(&mut h, "a"));
        h.switch(true);
        add(&mut h, "a");
        let old = h.session;
        h.switch(false);
        assert!(h.items.is_empty());
        assert!(!add(&mut h, "b"));
        h.switch(true);
        assert!(!h.add(old, "late".into()), "a read of the earlier listener");
        assert!(h.items.is_empty());
    }

    #[test]
    fn copying_again_makes_no_duplicate() {
        let mut h = on();
        add(&mut h, "a");
        add(&mut h, "b");
        let (id, state) = (h.items[1].id, Mutex::new(h));
        let mut written = String::new();
        let moved = copy_with(&state, id, |t| {
            written = t;
            Ok(())
        });
        assert_eq!((moved, written.as_str()), (Ok(true), "a"));
        // The listener then hears our own write.
        assert!(!add(&mut lock(&state), "a"));
        assert_eq!(texts(&lock(&state)), ["a", "b"]);
    }

    #[test]
    fn a_failed_or_unknown_copy_changes_nothing() {
        let mut h = on();
        add(&mut h, "a");
        add(&mut h, "b");
        let (id, state) = (h.items[1].id, Mutex::new(h));
        assert!(copy_with(&state, id, |_| Err("busy".into())).is_err());
        assert!(copy_with(&state, 99, |_| panic!("nothing to write")).is_err());
        assert_eq!(texts(&lock(&state)), ["b", "a"]);
        assert!(lock(&state).remove(id));
        assert_eq!(texts(&lock(&state)), ["b"]);
    }

    #[test]
    fn debug_output_has_no_text() {
        let mut h = on();
        add(&mut h, "hunter2-secret");
        let shown = format!("{:?} {:#?}", h.items, h.items[0]);
        assert!(shown.contains("id") && !shown.contains("hunter2"), "{shown}");
    }

    #[test]
    fn the_switch_is_saved_and_no_file_is_off() {
        let dir = std::env::temp_dir().join(format!("mimi-clipboard-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!load(&dir));
        assert!(save(&dir, true) && load(&dir));
        assert!(save(&dir, false) && !load(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
