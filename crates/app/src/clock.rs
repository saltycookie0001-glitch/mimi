//! The frame clock: a thread that posts one tick per composed frame while something moves, and sleeps otherwise.
//! The UI thread never waits for a frame.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

static RUN: AtomicBool = AtomicBool::new(false);
/// A tick is on its way: at most one waits in the queue.
static PENDING: AtomicBool = AtomicBool::new(false);

/// The tick arrived.
pub fn ticked() {
    PENDING.store(false, SeqCst);
}

pub struct Clock {
    thread: thread::Thread,
}

impl Clock {
    pub fn new(hwnd: HWND, message: u32) -> Self {
        let target = hwnd.0 as isize;
        let thread = thread::spawn(move || {
            // Waits that returned at once, one after another.
            let mut quick = 0u32;
            loop {
                while !RUN.load(SeqCst) {
                    thread::park();
                }
                // SAFETY: a plain wait and a post to a window that lives as long as the process.
                unsafe {
                    let asked = Instant::now();
                    // Where nothing is composed (another desktop, a locked session) the wait returns at once: do not spin.
                    let failed = DwmFlush().is_err();
                    quick = if failed || asked.elapsed() < Duration::from_millis(1) { quick.saturating_add(1) } else { 0 };
                    // One quick return is a late caller just before the vsync: only a run of them means no composition.
                    if quick >= 3 {
                        thread::sleep(Duration::from_millis(6));
                    }
                    if RUN.load(SeqCst) && !PENDING.swap(true, SeqCst) {
                        let _ = PostMessageW(Some(HWND(target as *mut _)), message, WPARAM(0), LPARAM(0));
                    }
                }
            }
        });
        Self { thread: thread.thread().clone() }
    }

    pub fn run(&self, on: bool) {
        if on != RUN.swap(on, SeqCst) && on {
            self.thread.unpark();
        }
    }
}
