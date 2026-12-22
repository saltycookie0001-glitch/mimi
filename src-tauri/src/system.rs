//! Watches Windows: hides Mimi while a full-screen app (game, video, slides) is in front
//! on Mimi's monitor, and shows it again after. It is also the one place that sets click-through (`set_click_through`).
//!
//! Why one layer: tao (the window library) keeps its own "visible" flag and re-applies it at EVERY style change
//! (each click-through flip): with the flag false it runs ShowWindow(SW_HIDE). The old watcher hid with tao
//! (`win.hide()`) but showed with a raw ShowWindow, so after the first full-screen app the flag stayed false and
//! every hover (a click-through flip) hid Mimi until the next 500 ms tick showed her again (found 2026-12-19, owner: "she
//! disappears when I hover, only a restart helps"). Now both hide and show are raw, so tao's flag stays true, and no
//! flip reaches the window while it is hidden (a flip would make tao show it and take focus).

use std::{
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    thread,
    time::{Duration, Instant},
};
use tauri::WebviewWindow;

/// True while the watcher keeps Mimi hidden for a full-screen app.
static HIDDEN: AtomicBool = AtomicBool::new(false);
/// What the page asked for last: true = clicks go through to the desktop.
static WANT_IGNORE: AtomicBool = AtomicBool::new(true);
/// What tao was given last (lib.rs starts with true).
static GIVEN_IGNORE: AtomicBool = AtomicBool::new(true);

/// Mimi's window handle, for `fullscreen_now` (other threads cannot reach the window).
#[cfg(windows)]
static OWN: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// True while a full-screen app, game or presentation covers Mimi's monitor.
#[cfg(windows)]
pub fn fullscreen_now() -> bool {
    OWN.get().is_some_and(|&own| fullscreen_why(own).is_some())
}

#[cfg(not(windows))]
pub fn fullscreen_now() -> bool {
    false
}

/// The page asks for click-through here (not through the window plugin), so a hidden window is never touched.
#[tauri::command]
pub fn set_click_through(win: WebviewWindow, on: bool) {
    WANT_IGNORE.store(on, SeqCst);
    if !HIDDEN.load(SeqCst) {
        apply_click_through(&win);
    }
}

fn apply_click_through(win: &WebviewWindow) {
    let want = WANT_IGNORE.load(SeqCst);
    match win.set_ignore_cursor_events(want) {
        Ok(()) => GIVEN_IGNORE.store(want, SeqCst),
        Err(e) => crate::trace::log_line(&format!("rust click-through failed want={want}: {e}")),
    }
}

#[derive(Debug, PartialEq)]
enum Act {
    Hide,
    Show,
    Keep,
}

/// Hide a visible window while a full-screen app is in front; show a hidden one when none is.
fn decide(full: bool, visible: bool) -> Act {
    match (full, visible) {
        (true, true) => Act::Hide,
        (false, false) => Act::Show,
        _ => Act::Keep,
    }
}

/// Test hook MIMI_TEST_FULLSCREEN="start,len[,period]": fakes a full-screen app `len` seconds long, from second `start` after the start (again every `period` s).
fn forced(spec: &str, secs: u64) -> bool {
    let n: Vec<u64> = spec.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    let (Some(&start), Some(&len)) = (n.first(), n.get(1)) else { return false };
    let Some(t) = secs.checked_sub(start) else { return false };
    match n.get(2) {
        Some(&p) if p > 0 => t % p < len,
        _ => t < len,
    }
}

/// Self-heal: the real click-through flag differs from what the page asked for on two ticks in a row (1 s).
#[derive(Default)]
struct Drift(u8);

impl Drift {
    fn step(&mut self, actual: bool, want: bool) -> bool {
        if actual == want {
            self.0 = 0;
            return false;
        }
        self.0 += 1;
        if self.0 >= 2 {
            self.0 = 0;
            return true;
        }
        false
    }
}

#[cfg(windows)]
pub fn spawn_fullscreen_watch(win: WebviewWindow) {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongW, IsWindowVisible}};
    if let Ok(h) = win.hwnd() {
        let _ = OWN.set(h.0 as usize);
    }
    thread::spawn(move || {
        let (started, fake, legacy) = (Instant::now(), hook!("MIMI_TEST_FULLSCREEN"), hook!("MIMI_TEST_LEGACY_HIDE").is_some());
        let mut last = ""; // the last action logged: a window that refuses to hide must not fill the log
        let mut drift = Drift::default();
        loop {
            thread::sleep(Duration::from_millis(500));
            let own = win.hwnd().map(|h| h.0 as usize).unwrap_or(0);
            // A ringing alarm must be seen, even over a full-screen video or game.
            let why = if crate::alarms::RINGING.load(SeqCst) {
                None
            } else if fake.as_deref().is_some_and(|s| forced(s, started.elapsed().as_secs())) {
                Some("test-forced".to_string())
            } else {
                fullscreen_why(own)
            };
            // Compare with the real window state, not a remembered flag: a show sent while the
            // lock screen is up (sleep / wake) can be lost, and Mimi must then come back by itself.
            // SAFETY: `own` is Mimi's live window handle.
            let visible = unsafe { IsWindowVisible(HWND(own as _)).as_bool() };
            if why.is_some() {
                HIDDEN.store(true, SeqCst); // before any hide: no click-through flip may reach a window that is going away (or that something else hid)
            }
            match decide(why.is_some(), visible) {
                Act::Hide => {
                    if last != "hide" {
                        crate::trace::log_line(&format!("rust fullscreen-hide why={}", why.as_deref().unwrap_or("?")));
                        last = "hide";
                        crate::calendar::watch::pause(); // the calendar dialog is out of sight: stop reading the clipboard (the dialog offers "look again")
                    }
                    if legacy { let _ = win.hide(); } else { show_window(own, false); } // legacy: the old tao hide (test hook, repro of the bug)
                }
                Act::Show => {
                    // "other" = something else hid Mimi (not this watcher): the cause is unknown, so say so.
                    if last != "show" {
                        crate::trace::log_line(&format!("rust show by={}", if HIDDEN.load(SeqCst) { "fullscreen-end" } else { "other-hid-it" }));
                        last = "show";
                    }
                    show_window(own, true);
                }
                Act::Keep => last = "",
            }
            if why.is_none() {
                if HIDDEN.swap(false, SeqCst) && WANT_IGNORE.load(SeqCst) != GIVEN_IGNORE.load(SeqCst) {
                    apply_click_through(&win); // a flip that came while hidden
                }
                if visible {
                    // SAFETY: plain style read on Mimi's window.
                    let actual = unsafe { GetWindowLongW(HWND(own as _), GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT != 0;
                    let want = WANT_IGNORE.load(SeqCst);
                    if drift.step(actual, want) {
                        crate::trace::log_line(&format!("rust heal click-through actual={actual} want={want}"));
                        apply_click_through(&win);
                        force_click_through(own, want);
                    }
                }
            }
        }
    });
}

#[cfg(windows)]
const WS_EX_TRANSPARENT: u32 = 0x20;
#[cfg(windows)]
const WS_EX_LAYERED: u32 = 0x8_0000;

/// Sets the click-through style bits directly (the heal: the window must not stay as it is when tao's own flags agree with the wrong state).
#[cfg(windows)]
fn force_click_through(own: usize, want: bool) {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongW, SetWindowPos},
    };
    let h = HWND(own as _);
    // SAFETY: `own` is Mimi's live window handle; the same style change tao makes.
    unsafe {
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let new = if want { ex | WS_EX_TRANSPARENT | WS_EX_LAYERED } else { ex & !(WS_EX_TRANSPARENT | WS_EX_LAYERED) };
        if new != ex {
            SetWindowLongW(h, GWL_EXSTYLE, new as i32);
            let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED | SWP_NOACTIVATE);
        }
    }
}

/// Shows (without taking the keyboard) or hides Mimi with a raw ShowWindow, never through tao (see the top of this file).
/// `win.show()` would make Mimi the active window and steal the keyboard from the
/// app the owner just returned to (for example after leaving a full-screen video).
#[cfg(windows)]
fn show_window(own: usize, show: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNOACTIVATE, ShowWindowAsync};
    // SAFETY: `own` is Mimi's live window handle.
    // Async: this runs on the watcher thread and must not wait for the UI thread.
    let _ = unsafe { ShowWindowAsync(HWND(own as _), if show { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
}

/// Why a full-screen app covers Mimi's monitor, or None. Text for the trace: the reason and the window class (never the title).
#[cfg(windows)]
fn fullscreen_why(own: usize) -> Option<String> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows::Win32::UI::Shell::{QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetClassNameW, GetForegroundWindow, GetShellWindow, GetWindowLongW, GetWindowRect, IsZoomed, WS_THICKFRAME,
    };

    // SAFETY: plain Win32 queries with valid out-pointers; handles are only compared and read.
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg.0 as usize == own || fg == GetShellWindow() {
            return None;
        }
        let mut class = [0u16; 32];
        let n = GetClassNameW(fg, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        // The desktop, Task view and Alt-Tab cover the screen but are not full-screen apps.
        if matches!(class.as_str(), "Progman" | "WorkerW" | "MultitaskingViewFrame" | "XamlExplorerHostIslandWindow" | "ForegroundStaging") {
            return None;
        }
        let (mon, mine) = (MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST), MonitorFromWindow(HWND(own as _), MONITOR_DEFAULTTONEAREST));
        if mon != mine {
            return None; // full screen on another monitor does not cover Mimi
        }
        // Exclusive full-screen games and slide shows (checked only for Mimi's monitor).
        if let Ok(s) = SHQueryUserNotificationState() {
            if s == QUNS_RUNNING_D3D_FULL_SCREEN {
                return Some(format!("d3d-state class={class}"));
            }
            if s == QUNS_PRESENTATION_MODE {
                return Some(format!("presentation-state class={class}"));
            }
        }
        // A maximized window also covers the monitor when the taskbar auto-hides; it is not full screen.
        if IsZoomed(fg).as_bool() || GetWindowLongW(fg, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0 {
            return None;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        if !GetMonitorInfoW(mon, &mut info).as_bool() || GetWindowRect(fg, &mut r).is_err() {
            return None;
        }
        let m = info.rcMonitor;
        (r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom)
            .then(|| format!("rect class={class} size={}x{}", r.right - r.left, r.bottom - r.top))
    }
}

#[cfg(not(windows))]
pub fn spawn_fullscreen_watch(_win: WebviewWindow) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hide_when_full_and_visible_show_when_not_full_and_hidden() {
        assert_eq!(decide(true, true), Act::Hide);
        assert_eq!(decide(false, false), Act::Show);
        assert_eq!(decide(true, false), Act::Keep);
        assert_eq!(decide(false, true), Act::Keep);
    }

    #[test]
    fn the_test_hook_fakes_a_full_screen_window_of_time() {
        assert!(!forced("10,5", 9));
        assert!(forced("10,5", 10));
        assert!(forced("10,5", 14));
        assert!(!forced("10,5", 15));
        assert!(forced("10,5,30", 41), "second cycle");
        assert!(!forced("10,5,30", 36));
        assert!(!forced("", 10) && !forced("x,y", 10) && !forced("10", 10), "bad spec: never full screen");
    }

    #[test]
    fn click_through_drift_heals_only_after_two_ticks_in_a_row() {
        let mut d = Drift::default();
        assert!(!d.step(false, true), "first tick: maybe a flip on its way");
        assert!(d.step(false, true), "second tick: heal");
        assert!(!d.step(false, true), "counter restarted");
        assert!(!d.step(true, true));
        assert!(!d.step(false, true), "a matching tick clears the count");
    }
}
