//! Music sleep timer: pauses the Windows media session at a set time.
//! The timer runs in Rust because webview timers slow down when the window is hidden.

use crate::events::{Emit, send};
use std::sync::Mutex;
use std::sync::mpsc::Sender;
use std::time::Duration;

/// End time in Unix ms, or 0 when the timer is off. Wall-clock time, so a PC that
/// sleeps past the end time pauses the music as soon as it wakes.
static ENDS_AT: Mutex<i64> = Mutex::new(0);

/// The sections under this lock only read or write one number, so a poisoned lock is still safe to use.
fn ends_at() -> std::sync::MutexGuard<'static, i64> {
    ENDS_AT.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Starts the timer for `minutes` (1..=600), or stops it with 0. Returns the end time.
pub fn sleep_timer_set(emit: &Emit, minutes: u32) -> Result<i64, String> {
    if minutes > 600 {
        return Err("bad minutes".into());
    }
    let ends = if minutes == 0 { 0 } else { now_ms() + i64::from(minutes) * 60_000 };
    *ends_at() = ends;
    send(emit, "sleep-timer", &ends);
    Ok(ends)
}

/// The end time now (0 = off), for a page that just loaded.
pub fn sleep_timer_now() -> i64 {
    *ends_at()
}

pub fn spawn(emit: Emit, media: Sender<String>) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let due = {
                let mut ends = ends_at();
                let due = *ends != 0 && now_ms() >= *ends;
                if due {
                    *ends = 0;
                }
                due
            };
            if due {
                // "pause" and not "toggle": music that is already paused must stay paused.
                // ponytail: the music stops at once. Upgrade: lower the volume over the last 30 s.
                // A second "pause" 2 s later covers a player that missed the first one.
                // ponytail: a failed pause is not reported. Upgrade: make media::control return the result.
                if media.send("pause".into()).is_err() {
                    eprintln!("mimi: sleep timer could not reach the media thread");
                }
                // Send the value now, not 0: the owner can start a new timer in the gap.
                send(&emit, "sleep-timer", &*ends_at());
                std::thread::sleep(Duration::from_secs(2));
                let _ = media.send("pause".into());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_sleep_timer() {
        let (emit, seen) = crate::events::recorder();
        let ends = sleep_timer_set(&emit, 5).unwrap();
        sleep_timer_set(&emit, 0).unwrap();
        assert!(sleep_timer_set(&emit, 601).is_err());
        assert_eq!(seen(), [format!("sleep-timer {ends}"), "sleep-timer 0".to_string()]);
    }
}
