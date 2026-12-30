//! The Shelf's worker thread: every call into mimi-core that may wait (the list lock, a disk, a network adapter)
//! runs here or on a short thread of its own. The answers go to the UI thread as Reply values.

use crate::events::{self, Ev};
use mimi_core::events::Emit;
use mimi_core::shelf::{self, Item, SaveState, beam::cmd, notes, ocr};
use serde_json::{Value, json};
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, Once, OnceLock};
use std::time::Duration;

/// Decoded thumbnails kept at most (176 x 112 x 4 bytes each, about 5 MB together). Older pictures show their name.
const THUMBS: usize = 64;

pub struct Pic {
    pub item: Item,
    pub thumb: Option<SharedPixelBuffer<Rgba8Pixel>>,
    /// The file is not on disk any more.
    pub missing: bool,
}

/// A short line that says what happened.
#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Saved,
    Copied,
    CopyFailed,
    LinkCopied,
    PdfReady,
    JpgReady,
    NoLanguage,
    NoWifi,
    Ocr(usize),
    Error(String),
}

pub enum Cmd {
    /// The panel shows (true: thumbnails are wanted) or went away (false: free them).
    Show(bool),
    Refresh,
    Delete(String),
    Pin(String, bool),
    Note(String),
    Open(String),
    Copy(String, Msg),
    Adapters,
    BeamStart {
        turn: u32,
        ip: String,
        id: Option<String>,
        path: Option<String>,
    },
    BeamStop,
    /// Answers when all commands before it are done.
    Flush(Sender<()>),
}

pub enum Reply {
    List(Vec<Pic>, SaveState),
    Msg(Msg),
    /// The text reading or the conversion of this item ended.
    Done(String, Msg),
    NoteSaved,
    Adapters(Vec<(String, String)>),
    Beam(u32, Result<Value, String>),
    Drag(mimi_shell::drop::Drag),
}

static TX: OnceLock<Sender<Cmd>> = OnceLock::new();
static REPLIES: Mutex<Vec<Reply>> = Mutex::new(Vec::new());

/// True in a test run (a scratch data folder or a run without the owner's mouse): nothing leaves this process.
/// No clipboard, no program opened, no network listener, no watcher.
pub fn testing() -> bool {
    static TESTING: OnceLock<bool> = OnceLock::new();
    *TESTING.get_or_init(|| std::env::var_os("MIMI_SCRATCH").is_some() || std::env::args().any(|a| a == "--no-input" || a == "--off-screen"))
}

pub fn send(c: Cmd) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(c);
    }
}

/// Waits, not longer than `timeout`, until the commands sent before are done. false: they are not.
pub fn drain(timeout: Duration) -> bool {
    drained(TX.get(), timeout)
}

/// No worker was started: nothing waits. A worker that died took its commands with it: they are not done.
fn drained(worker: Option<&Sender<Cmd>>, timeout: Duration) -> bool {
    let Some(worker) = worker else { return true };
    let (tx, done) = channel();
    worker.send(Cmd::Flush(tx)).is_ok() && done.recv_timeout(timeout).is_ok()
}

/// For any thread: hands an answer to the UI thread.
pub fn post(r: Reply) {
    REPLIES.lock().unwrap_or_else(|e| e.into_inner()).push(r);
    // Fails only when the loop has ended: nothing is left to show it to.
    let _ = slint::invoke_from_event_loop(|| events::push(Ev::Core("shelf-reply".into(), Value::Null)));
}

pub fn replies() -> Vec<Reply> {
    std::mem::take(&mut *REPLIES.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Switches the watchers. Their threads start at the first "on" and then rest while it is off.
pub fn watch(on: bool) {
    static SPAWNED: Once = Once::new();
    if on {
        SPAWNED.call_once(shelf::clip::spawn);
    }
    shelf::shelf_enable(on);
}

/// Loads the shelf and starts the thread. `watch`: also adopt snips from the clipboard and the screenshot folder.
pub fn start(config: PathBuf, local: PathBuf, emit: Emit, watch: bool) {
    let (tx, rx) = channel();
    if TX.set(tx).is_err() {
        return;
    }
    std::thread::spawn(move || {
        shelf::open_shelf(&config, &local, &emit);
        if watch {
            self::watch(true);
        }
        run(&rx, &emit);
    });
}

type Thumbs = HashMap<String, SharedPixelBuffer<Rgba8Pixel>>;

fn run(rx: &Receiver<Cmd>, emit: &Emit) {
    let mut thumbs = Thumbs::new();
    let mut shown = false;
    post_list(&mut thumbs, shown);
    while let Ok(first) = rx.recv() {
        let mut list = false;
        // A burst of commands makes one list.
        for c in std::iter::once(first).chain(rx.try_iter()) {
            match c {
                Cmd::Show(on) => {
                    shown = on;
                    if on {
                        list = true;
                    } else {
                        thumbs = Thumbs::new();
                    }
                }
                Cmd::Refresh => list = true,
                Cmd::Delete(id) => {
                    fail(shelf::shelf_delete(id));
                    list = true;
                }
                Cmd::Pin(id, on) => {
                    fail(shelf::shelf_pin(id, on));
                    list = true;
                }
                Cmd::Note(text) => {
                    match notes::shelf_add_note(text) {
                        Ok(_) => post(Reply::NoteSaved),
                        Err(e) => post(Reply::Msg(Msg::Error(e))),
                    }
                    list = true;
                }
                Cmd::Open(id) => open(id),
                Cmd::Copy(text, done) => post(Reply::Msg(copy(text, done))),
                Cmd::Adapters => post(Reply::Adapters(adapters())),
                Cmd::BeamStart { turn, ip, id, path } => post(Reply::Beam(turn, beam_start(emit, ip, id, path))),
                Cmd::BeamStop => cmd::beam_stop(),
                Cmd::Flush(done) => {
                    let _ = done.send(());
                }
            }
        }
        if list {
            post_list(&mut thumbs, shown);
        }
    }
}

fn fail(r: Result<(), String>) {
    if let Err(e) = r {
        post(Reply::Msg(Msg::Error(e)));
    }
}

fn post_list(thumbs: &mut Thumbs, shown: bool) {
    let items = shelf::shelf_items();
    thumbs.retain(|id, _| items.iter().any(|i| &i.id == id));
    let mut pics = Vec::with_capacity(items.len());
    for item in items {
        let missing = !item.file.is_empty() && !shelf::drag_path(item.id.clone()).is_ok_and(|p| p.is_file());
        if shown
            && !item.file.is_empty()
            && !thumbs.contains_key(&item.id)
            && thumbs.len() < THUMBS
            && let Some((w, h, rgba)) = shelf::thumb_rgba(&item.id)
        {
            thumbs.insert(item.id.clone(), SharedPixelBuffer::clone_from_slice(&rgba, w, h));
        }
        pics.push(Pic { thumb: thumbs.get(&item.id).cloned(), item, missing });
    }
    post(Reply::List(pics, shelf::save_state()));
}

fn open(id: String) {
    if testing() {
        return;
    }
    fail(shelf::shelf_open(&mimi_shell::opener::opener(), id));
}

fn copy(text: String, done: Msg) -> Msg {
    if testing() {
        return done;
    }
    match shelf::clip::clipboard_write(text) {
        Ok(()) => done,
        Err(_) => Msg::CopyFailed,
    }
}

/// Reads the text of a picture, or makes a JPG or PDF of it, on a thread of its own: both can take seconds.
pub fn make(id: String, what: &'static str) {
    std::thread::spawn(move || {
        let msg = match what {
            "text" => match mimi_core::async_runtime::block_on(ocr::shelf_ocr_read(id.clone())) {
                Ok((text, ..)) => {
                    let n = text.chars().count();
                    if n == 0 { Msg::Ocr(0) } else { copy(text, Msg::Ocr(n)) }
                }
                Err(e) if e == "no-language" => Msg::NoLanguage,
                Err(e) => Msg::Error(e),
            },
            _ => match mimi_core::async_runtime::block_on(shelf::shelf_convert(id.clone(), what.to_string())) {
                Ok(()) if what == "pdf" => Msg::PdfReady,
                Ok(()) => Msg::JpgReady,
                Err(e) => Msg::Error(e),
            },
        };
        post(Reply::Done(id, msg));
    });
}

/// (address, name). A test run lists a made-up network and never asks Windows.
fn adapters() -> Vec<(String, String)> {
    if testing() {
        return match std::env::var("MIMI_SHELF_BEAM").unwrap_or_default().as_str() {
            "none" => Vec::new(),
            "pick" => vec![("192.168.1.20".into(), "Wi-Fi".into()), ("10.0.0.7".into(), "Ethernet".into())],
            _ => vec![("192.168.1.20".into(), "Wi-Fi".into())],
        };
    }
    let list = serde_json::to_value(cmd::beam_adapters()).unwrap_or_default();
    let list = list.as_array().map_or(&[][..], Vec::as_slice);
    list.iter().filter_map(|a| Some((a["ip"].as_str()?.to_string(), a["name"].as_str()?.to_string()))).collect()
}

fn beam_start(emit: &Emit, ip: String, id: Option<String>, path: Option<String>) -> Result<Value, String> {
    if testing() {
        // No listener: the answer of the core, made up. MIMI_SHELF_BEAM picks the state for a picture.
        let scene = std::env::var("MIMI_SHELF_BEAM").unwrap_or_default();
        let name = id.and_then(|id| shelf::shelf_items().into_iter().find(|i| i.id == id)).map(|i| i.name).unwrap_or_default();
        let (state, n, desk) = match scene.as_str() {
            "sent" => ("sent", 0, "none"),
            "closed" => ("closed", 0, "none"),
            "received" => ("received", 2, "ok"),
            _ => ("waiting", 0, "none"),
        };
        return Ok(json!({"url": "http://192.168.1.20:49152/0123456789abcdef0123456789abcdef", "secs": 300, "name": name,
            "status": {"state": state, "n": n, "seen": scene == "received", "desk": desk}}));
    }
    let info = cmd::beam_start(emit, ip, id, path, mimi_shell::drop::was_dropped)?;
    serde_json::to_value(info).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_worker_that_answers_in_time_counts_as_done() {
        let short = Duration::from_millis(20);
        assert!(drained(None, short), "no worker was started");
        let (tx, rx) = channel();
        assert!(!drained(Some(&tx), short), "a busy worker");
        let worker = std::thread::spawn(move || {
            let _busy = rx.recv(); // the command of the check above
            match rx.recv() {
                Ok(Cmd::Flush(done)) => done.send(()).unwrap(),
                _ => panic!("no flush"),
            }
            drop(rx.recv()); // dies with the next command not done
        });
        assert!(drained(Some(&tx), Duration::from_secs(5)));
        assert!(!drained(Some(&tx), Duration::from_secs(5)), "the worker died with the command");
        worker.join().unwrap();
        assert!(!drained(Some(&tx), short), "the worker is gone");
    }
}
