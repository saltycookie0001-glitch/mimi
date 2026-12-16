//! Watches Windows: hides Mimi while a full-screen app (game, video, slides) is in front
//! on Mimi's monitor, and shows it again after.

use std::{thread, time::Duration};
use tauri::WebviewWindow;

/// Mimi's window handle, for `fullscreen_now` (other threads cannot reach the window).
#[cfg(windows)]
static OWN: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// True while a full-screen app, game or presentation covers Mimi's monitor.
#[cfg(windows)]
pub fn fullscreen_now() -> bool {
    OWN.get().is_some_and(|&own| is_fullscreen(own))
}

#[cfg(not(windows))]
pub fn fullscreen_now() -> bool {
    false
}

#[cfg(windows)]
pub fn spawn_fullscreen_watch(win: WebviewWindow) {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsWindowVisible};
    if let Ok(h) = win.hwnd() {
        let _ = OWN.set(h.0 as usize);
    }
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(500));
        let own = win.hwnd().map(|h| h.0 as usize).unwrap_or(0);
        // A ringing alarm must be seen, even over a full-screen video or game.
        let full = is_fullscreen(own) && !crate::alarms::RINGING.load(std::sync::atomic::Ordering::SeqCst);
        // Compare with the real window state, not a remembered flag: a show sent while the
        // lock screen is up (sleep / wake) can be lost, and Mimi must then come back by itself.
        // SAFETY: `own` is Mimi's live window handle.
        let visible = unsafe { IsWindowVisible(HWND(own as _)).as_bool() };
        if full && visible {
            let _ = win.hide();
        } else if !full && !visible {
            show_no_focus(own);
        }
    });
}

/// `win.show()` would make Mimi the active window and steal the keyboard from the
/// app the owner just returned to (for example after leaving a full-screen video).
#[cfg(windows)]
fn show_no_focus(own: usize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindowAsync};
    // SAFETY: `own` is Mimi's live window handle.
    // Async: this runs on the watcher thread and must not wait for the UI thread.
    let _ = unsafe { ShowWindowAsync(HWND(own as _), SW_SHOWNOACTIVATE) };
}

#[cfg(windows)]
fn is_fullscreen(own: usize) -> bool {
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
            return false;
        }
        let mut class = [0u16; 32];
        let n = GetClassNameW(fg, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        // The desktop, Task view and Alt-Tab cover the screen but are not full-screen apps.
        if matches!(class.as_str(), "Progman" | "WorkerW" | "MultitaskingViewFrame" | "XamlExplorerHostIslandWindow" | "ForegroundStaging") {
            return false;
        }
        let (mon, mine) = (MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST), MonitorFromWindow(HWND(own as _), MONITOR_DEFAULTTONEAREST));
        if mon != mine {
            return false; // full screen on another monitor does not cover Mimi
        }
        // Exclusive full-screen games and slide shows (checked only for Mimi's monitor).
        if let Ok(s) = SHQueryUserNotificationState()
            && (s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE)
        {
            return true;
        }
        // A maximized window also covers the monitor when the taskbar auto-hides; it is not full screen.
        if IsZoomed(fg).as_bool() || GetWindowLongW(fg, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0 {
            return false;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        if !GetMonitorInfoW(mon, &mut info).as_bool() || GetWindowRect(fg, &mut r).is_err() {
            return false;
        }
        let m = info.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

#[cfg(not(windows))]
pub fn spawn_fullscreen_watch(_win: WebviewWindow) {}
