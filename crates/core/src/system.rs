//! The part of the app's system.rs that needs no window library: is a full-screen app up on Mimi's monitor?
//! The watcher that hides Mimi and click-through stay with the window.

#[cfg(windows)]
static OWN: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// The window owner hands in Mimi's HWND once (the app's watcher did this itself). Without it nothing counts as full screen.
#[cfg(windows)]
pub fn set_window(own: usize) {
    let _ = OWN.set(own);
}

/// True while a full-screen app, game or presentation covers Mimi's monitor.
#[cfg(windows)]
pub fn fullscreen_now() -> bool {
    OWN.get().is_some_and(|&own| covers_screen(own))
}

#[cfg(not(windows))]
pub fn fullscreen_now() -> bool {
    false
}

/// For the page: is a full-screen app up (Mimi must not pop open then)?
pub fn is_fullscreen() -> bool {
    fullscreen_now()
}

/// True when a full-screen app, game or presentation covers Mimi's monitor.
#[cfg(windows)]
fn covers_screen(own: usize) -> bool {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows::Win32::UI::Shell::{QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
    use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetClassNameW, GetForegroundWindow, GetShellWindow, GetWindowLongW, GetWindowRect, IsZoomed, WS_THICKFRAME};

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
        if let Ok(s) = SHQueryUserNotificationState() {
            if s == QUNS_RUNNING_D3D_FULL_SCREEN {
                return true;
            }
            if s == QUNS_PRESENTATION_MODE {
                return true;
            }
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
