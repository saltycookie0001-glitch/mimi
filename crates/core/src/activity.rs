//! How long the owner has been away from the keyboard and mouse (one place for every feature that needs it).

use crate::events::{Emit, send};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

/// Milliseconds since the last key or mouse input of this Windows session.
#[cfg(windows)]
pub fn idle_ms() -> u32 {
    use w62::Win32::System::SystemInformation::GetTickCount;
    use w62::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `info` is a valid out-structure with its size set.
    if unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        // SAFETY: plain query. The tick counter wraps after 49 days, hence wrapping_sub.
        unsafe { GetTickCount() }.wrapping_sub(info.dwTime)
    } else {
        0
    }
}

#[cfg(not(windows))]
pub fn idle_ms() -> u32 {
    0
}

static YAWN_ON: AtomicBool = AtomicBool::new(false);
/// This long without input is "away"; the next input after it is a return.
const AWAY_S: u32 = 600;
const BACK_S: u32 = 10;

/// True when input came back (idle now under 10 s) after at least 10 minutes without input.
pub fn returned(prev_idle_s: u32, idle_s: u32) -> bool {
    prev_idle_s >= AWAY_S && idle_s < BACK_S
}

/// Settings switch "Wake-up yawn": while off the thread below does nothing.
pub fn yawn_enable(on: bool) {
    YAWN_ON.store(on, Ordering::SeqCst);
}

/// Tells the page ("idle-return") when the owner comes back after 10+ minutes away. One look every 5 s.
fn say_return(emit: &Emit, idle_secs: u32) {
    send(emit, "idle-return", &serde_json::json!({ "idle_secs": idle_secs }));
}

pub fn spawn_return(emit: Emit) {
    // Test hook: MIMI_TEST_YAWN=1 sends one return 8 s after the start.
    let test = hook!("MIMI_TEST_YAWN").is_some_and(|v| v == "1");
    std::thread::spawn(move || {
        if test {
            std::thread::sleep(Duration::from_secs(8));
            say_return(&emit, 900);
        }
        let mut prev = 0;
        let mut at = SystemTime::now();
        loop {
            std::thread::sleep(Duration::from_secs(5));
            // The wall clock keeps going while the PC sleeps; the input timer does not: a long gap between looks counts as time away.
            let gap = SystemTime::now().duration_since(at).map_or(0, |d| d.as_secs().min(u32::MAX as u64) as u32);
            at = SystemTime::now();
            if !YAWN_ON.load(Ordering::SeqCst) {
                prev = 0;
                continue;
            }
            let idle = idle_ms() / 1000;
            let away = prev.max(if gap >= 60 { gap } else { 0 });
            if returned(away, idle) {
                say_return(&emit, away);
            }
            prev = idle;
        }
    });
}

/// Gaps shorter than this count as use; longer ones pause the count; this long or more reset it.
pub const PAUSE_S: u32 = 120;
pub const RESET_S: u32 = 300;

/// One sample of active use: `secs` of use so far, `idle_ms` since the last input, `dt` seconds since the last sample.
/// A time jump (sleep, clock change) adds at most 10 s.
pub fn step(secs: u64, idle_ms: u32, dt: u64) -> u64 {
    let idle = idle_ms / 1000;
    if idle >= RESET_S {
        0
    } else if idle >= PAUSE_S {
        secs
    } else {
        secs + dt.min(10)
    }
}

#[cfg(test)]
mod tests {
    use super::{returned, say_return, step};

    #[test]
    fn emits_idle_return() {
        let (emit, seen) = crate::events::recorder();
        say_return(&emit, 900);
        assert_eq!(seen(), [r#"idle-return {"idle_secs":900}"#]);
    }

    #[test]
    fn a_return_needs_ten_minutes_away_then_input() {
        assert!(returned(600, 0));
        assert!(returned(5000, 9));
        assert!(!returned(599, 0), "not away long enough");
        assert!(!returned(700, 10), "still away");
        assert!(!returned(0, 0), "just using the PC");
    }

    #[test]
    fn counts_pauses_and_resets() {
        assert_eq!(step(100, 1_000, 5), 105);
        assert_eq!(step(100, 130_000, 5), 100, "2 minutes away pauses");
        assert_eq!(step(100, 300_000, 5), 0, "5 minutes away is a break");
        assert_eq!(step(100, 0, 3600), 110, "a time jump adds at most 10 s");
    }
}
