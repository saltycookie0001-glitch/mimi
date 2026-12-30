//! Break reminder 20-20-20: after 20 minutes of use Mimi says "look away for 20 seconds".
//! This thread only counts use (activity.rs) and tells the page when a break is due; the page shows it.

use crate::activity;
use crate::events::{Emit, send};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Off until the page sends its Settings choice at start.
static ENABLED: AtomicBool = AtomicBool::new(false);
/// Seconds of use since the last break.
static USED: AtomicU64 = AtomicU64::new(0);
const DUE_S: u64 = 20 * 60;
const SAMPLE: Duration = Duration::from_secs(5);
/// Ask again this often while the page cannot show the break (Mimi is tucked).
const RETRY: Duration = Duration::from_secs(60);

/// What stops a reminder for now.
#[derive(Default, Clone, Copy)]
struct Blocks {
    fullscreen: bool,
    alarm: bool,
}

fn due(used: u64, enabled: bool, limit: u64, b: Blocks) -> bool {
    enabled && used >= limit && !b.fullscreen && !b.alarm
}
pub fn breaks_enable(on: bool) {
    ENABLED.store(on, Ordering::SeqCst);
    if !on {
        USED.store(0, Ordering::SeqCst);
    }
}

/// The page started the break: count again from zero.
pub fn breaks_taken() {
    USED.store(0, Ordering::SeqCst);
}

fn say(emit: &Emit) {
    send(emit, "break-start", &20);
}

pub fn spawn(emit: Emit) {
    // Test hook: MIMI_BREAK_TEST=1 makes a break due after 15 s and counts the PC as always in use.
    let test = hook!("MIMI_BREAK_TEST").is_some_and(|v| v == "1");
    let limit = if test { 15 } else { DUE_S };
    std::thread::spawn(move || {
        let (mut last, mut next_ask) = (Instant::now(), Instant::now());
        loop {
            std::thread::sleep(SAMPLE);
            let dt = last.elapsed().as_secs();
            last = Instant::now();
            if !ENABLED.load(Ordering::SeqCst) {
                continue;
            }
            let idle = if test { 0 } else { activity::idle_ms() };
            let used = activity::step(USED.load(Ordering::SeqCst), idle, dt);
            USED.store(used, Ordering::SeqCst);
            let blocks = Blocks { fullscreen: crate::system::fullscreen_now(), alarm: crate::alarms::RINGING.load(Ordering::SeqCst) || crate::alarms::due_within(120_000) };
            if due(used, true, limit, blocks) && Instant::now() >= next_ask {
                next_ask = Instant::now() + RETRY;
                say(&emit);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{Blocks, due, say};

    #[test]
    fn emits_break_start() {
        let (emit, seen) = crate::events::recorder();
        say(&emit);
        assert_eq!(seen(), ["break-start 20"]);
    }

    #[test]
    fn due_only_when_free() {
        let free = Blocks::default();
        assert!(due(1200, true, 1200, free));
        assert!(!due(1199, true, 1200, free), "not yet");
        assert!(!due(5000, false, 1200, free), "switched off");
        assert!(!due(5000, true, 1200, Blocks { fullscreen: true, ..free }), "full-screen app");
        assert!(!due(5000, true, 1200, Blocks { alarm: true, ..free }), "alarm near");
    }
}
