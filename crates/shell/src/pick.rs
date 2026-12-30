//! Colour picker, input part (mimi-1.2 pick.rs and its browser eyedropper). Only while a pick runs, one thread reads
//! the small square of screen pixels under the cursor, holds Enter and Esc as global keys and, with a low-level mouse
//! hook, takes the clicks: left picks, right cancels, and neither reaches the program below. A change of the window in
//! front, a screen that cannot be read and a time limit end it too. However it ends, also by a panic, the hook and the
//! keys are given back. Nothing of the screen is stored or sent anywhere.

use crate::hotkey::{Key, Keys};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::SeqCst};
use std::time::{Duration, Instant};

mod screen;
pub use screen::{WinScreen, read_cells};

/// The square that is read, pixels a side; the middle one is the picked one.
pub const CELLS: usize = 11;
/// After this a pick ends by itself (mimi-1.2 MAX_SECS).
const MAX: Duration = Duration::from_secs(60);
/// The window in front may still change this long after the start (the closing panel gives the focus back).
const SETTLE: Duration = Duration::from_millis(350);
/// One look about this often: smooth to the eye, and nothing runs when no pick does.
const TICK: Duration = Duration::from_millis(16);
/// A still cursor is read again this often (the screen below it may change).
const STILL: Duration = Duration::from_millis(50);
/// A button that the pick took is waited for this long, so the program below gets no lone release.
const RELEASE: Duration = Duration::from_secs(1);

static BUSY: AtomicBool = AtomicBool::new(false);
/// 0 = nothing, 1 = pick, 2 = cancel
static KEY: AtomicU8 = AtomicU8::new(0);

/// What is under the cursor: its place in physical screen px and the square around it, 0x00RRGGBB, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub at: (i32, i32),
    pub cells: Vec<u32>,
}

impl Look {
    /// "#RRGGBB" of the middle pixel, or "" when it could not be read.
    pub fn hex(&self) -> String {
        self.cells.get(CELLS * CELLS / 2).map(|c| format!("#{:06X}", c & 0x00FF_FFFF)).unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Live(Look),
    /// The picked colour, or None (cancelled or timed out).
    Done(Option<String>),
}

/// A mouse button that the pick took, released. A left one says where it went down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Left((i32, i32)),
    Right,
}

/// What the pick thread needs of the desktop. A test has its own: no hook, no screen.
pub trait Screen {
    /// None: the screen cannot be seen (locked, the secure desktop).
    fn cursor(&mut self) -> Option<(i32, i32)>;
    /// The CELLS x CELLS pixels with this one in the middle.
    fn cells(&mut self, at: (i32, i32)) -> Option<Vec<u32>>;
    /// The window in front, 0 while there is none.
    fn foreground(&mut self) -> usize;
    fn click(&mut self) -> Option<Click>;
    /// The left button that was taken went down here (said once).
    fn press(&mut self) -> Option<(i32, i32)>;
    /// A button that was taken is still down.
    fn held(&mut self) -> bool;
    /// The pick is decided: presses from here on belong to the program below.
    fn ending(&mut self);
    /// Waits at most this long and lets the hook be served meanwhile.
    fn wait(&mut self, limit: Duration);
}

/// Enter (true) and Escape (false) of the running pick.
pub fn pressed(enter: bool) {
    KEY.store(if enter { 1 } else { 2 }, SeqCst);
}

pub fn cancel() {
    if BUSY.load(SeqCst) {
        KEY.store(2, SeqCst);
    }
}

pub fn busy() -> bool {
    BUSY.load(SeqCst)
}

/// Cancels and waits until the hook and the keys are given back; false: not within the limit.
pub fn stop_and_wait(limit: Duration) -> bool {
    cancel();
    let from = Instant::now();
    while busy() && from.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(5));
    }
    !busy()
}

/// One pick. Whatever ends it (a pick, Esc, the time limit, even a panic), dropping this gives Enter and Esc
/// back to the other programs, clears BUSY and tells the host.
struct Session {
    keys: Arc<dyn Keys>,
    on: Box<dyn Fn(Pick) + Send>,
    picked: Option<String>,
    started: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.keys.unregister(Key::PickEnter);
        self.keys.unregister(Key::PickEsc);
        BUSY.store(false, SeqCst);
        if self.started {
            (self.on)(Pick::Done(self.picked.take()));
        }
    }
}

/// Why a pick did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    Busy,
    KeyTaken,
    /// No thread, no hook or no access to the screen.
    Failed,
}

/// Starts a pick. `screen` is made on the pick thread (a hook belongs to its thread). `on` runs there too and must
/// only queue.
pub fn start<S: Screen>(keys: Arc<dyn Keys>, screen: impl FnOnce() -> Option<S> + Send + 'static, on: impl Fn(Pick) + Send + 'static) -> Result<(), Refused> {
    start_with(keys, screen, MAX, on)
}

fn start_with<S: Screen>(keys: Arc<dyn Keys>, screen: impl FnOnce() -> Option<S> + Send + 'static, max: Duration, on: impl Fn(Pick) + Send + 'static) -> Result<(), Refused> {
    if BUSY.swap(true, SeqCst) {
        return Err(Refused::Busy);
    }
    // from here on, every exit gives the keys back
    let mut session = Session { keys: keys.clone(), on: Box::new(on), picked: None, started: false };
    if !keys.register(Key::PickEnter) || !keys.register(Key::PickEsc) {
        return Err(Refused::KeyTaken);
    }
    KEY.store(0, SeqCst);
    let (ready, up) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new().name("mimi-pick".into()).spawn(move || {
        // Declared after the session, so it is dropped before it: the hook goes first.
        let made = screen();
        let Some(mut screen) = made else {
            drop(session);
            let _ = ready.send(false);
            return;
        };
        session.started = true;
        let _ = ready.send(true);
        session.picked = run(&mut screen, &*session.on, max);
        drop(screen);
        drop(session);
    });
    // If the thread could not start, its closure (and the session in it) was dropped: the keys are free again.
    match spawned {
        Ok(_) if up.recv() == Ok(true) => Ok(()),
        _ => Err(Refused::Failed),
    }
}

/// The loop of one pick: the picked colour, or None.
fn run<S: Screen>(screen: &mut S, on: &dyn Fn(Pick), max: Duration) -> Option<String> {
    let start = Instant::now();
    let mut front = 0;
    let mut last: Option<Look> = None;
    let mut read_at = start;
    // The pixels under the last left press, read at once: by the release the magnifier may be over that place.
    let mut under: Option<Look> = None;
    let picked = loop {
        screen.wait(TICK);
        if let Some(at) = screen.press() {
            under = screen.cells(at).map(|cells| Look { at, cells });
        }
        let click = screen.click();
        let key = KEY.swap(0, SeqCst);
        if key == 2 || click == Some(Click::Right) || start.elapsed() >= max {
            break None;
        }
        // A click picks the pixel where it went down, Enter the one under the cursor now.
        let at = match click {
            Some(Click::Left(at)) => Some(at),
            _ => screen.cursor(),
        };
        let Some(at) = at else { break None };
        let done = key == 1 || click.is_some();
        if done || last.as_ref().is_none_or(|l| l.at != at) || read_at.elapsed() >= STILL {
            read_at = Instant::now();
            let pressed = under.take_if(|l| click.is_some() && l.at == at);
            // A screen that cannot be read ends the pick.
            let Some(now) = pressed.or_else(|| screen.cells(at).map(|cells| Look { at, cells })) else { break None };
            if done {
                break Some(now.hex()).filter(|h| !h.is_empty());
            }
            if last.as_ref() != Some(&now) {
                on(Pick::Live(now.clone()));
                last = Some(now);
            }
        }
        // Focus loss: the owner went to another window.
        let now = screen.foreground();
        if start.elapsed() < SETTLE || front == 0 {
            front = now;
        } else if now != 0 && now != front {
            break None;
        }
    };
    screen.ending();
    let from = Instant::now();
    while screen.held() && from.elapsed() < RELEASE {
        screen.wait(TICK);
        // A click in this time is taken and dropped, so that it does not end every wait at once.
        let _ = (screen.press(), screen.click());
    }
    picked
}

#[cfg(test)]
mod tests;
