//! Sends the global cursor to the page (the window ignores the mouse most of the time, so the webview cannot see it).

use serde::Serialize;
use std::{thread, time::{Duration, Instant}};
use tauri::{AppHandle, Emitter, WebviewWindow};

#[derive(Clone, Serialize, PartialEq, Debug)]
struct Cursor {
    x: f64,
    y: f64,
}

/// The cursor in physical screen pixels. Windows answers at once; `app.cursor_position()` would wait for the UI thread.
#[cfg(windows)]
fn cursor_raw(_: &AppHandle) -> Option<(f64, f64)> {
    use windows::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};
    let mut p = POINT::default();
    // SAFETY: `p` is a valid out-structure.
    unsafe { GetCursorPos(&mut p) }.ok().map(|_| (f64::from(p.x), f64::from(p.y)))
}

#[cfg(not(windows))]
fn cursor_raw(app: &AppHandle) -> Option<(f64, f64)> {
    app.cursor_position().ok().map(|c| (c.x, c.y))
}

/// Screen pixels to CSS pixels relative to the window (its position and scale factor).
fn relative(c: (f64, f64), pos: (i32, i32), scale: f64) -> Cursor {
    Cursor { x: ((c.0 - f64::from(pos.0)) / scale).round(), y: ((c.1 - f64::from(pos.1)) / scale).round() }
}

/// The window ignores the mouse most of the time (clicks pass through to the desktop),
/// so the webview cannot see the cursor. Rust reads the global cursor and sends it,
/// in CSS pixels relative to the window, about 60 times a second when it moves.
/// Every call that asks the window (position, scale) is a blocking round trip to the UI thread, so a still
/// cursor costs none, and a moving one asks at most twice a second (the window never moves by itself).
// ponytail: a window that moves while the cursor is still is noticed at the next cursor move. Upgrade: Moved and ScaleFactorChanged window events.
pub fn spawn(app: AppHandle, win: WebviewWindow) {
    thread::spawn(move || {
        let (mut last, mut raw_last) = (Cursor { x: f64::NAN, y: f64::NAN }, (f64::NAN, f64::NAN));
        let mut geo: Option<((i32, i32), f64, Instant)> = None;
        let quiet = hook!("MIMI_TEST_QUIET").is_some(); // test hook: a real mouse must not change a CPU measurement
        loop {
            thread::sleep(Duration::from_millis(16));
            let Some(c) = cursor_raw(&app) else { continue };
            if c == raw_last {
                continue;
            }
            if geo.is_none_or(|(_, _, at)| at.elapsed() >= Duration::from_millis(500))
                && let (Ok(p), Ok(s)) = (win.outer_position(), win.scale_factor())
            {
                geo = Some(((p.x, p.y), s, Instant::now()));
            }
            let Some((pos, s, _)) = geo else { continue };
            raw_last = c;
            let cur = relative(c, pos, s);
            if cur != last {
                if !quiet {
                    let _ = win.emit("cursor", &cur);
                }
                last = cur;
            }
        }
    });
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_pixels_become_css_pixels_inside_the_window() {
        assert_eq!(relative((960.0, 10.0), (720, 0), 1.0), Cursor { x: 240.0, y: 10.0 });
        assert_eq!(relative((1000.0, 30.0), (720, 0), 1.5), Cursor { x: 187.0, y: 20.0 }, "150% scale: 280 / 1.5 = 186.67");
        assert_eq!(relative((100.0, 5.0), (720, 0), 1.0), Cursor { x: -620.0, y: 5.0 }, "outside the window to the left");
    }
}
