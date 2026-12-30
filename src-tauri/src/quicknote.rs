//! Ctrl+Alt+N: opens the quick note field from anywhere. The window must take the keyboard to type,
//! so Mimi remembers the window the owner was in and gives the keyboard back when the note is done.

use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{AppHandle, Emitter, Manager};
#[cfg(windows)]
use w62::Win32::{
    Foundation::HWND,
    System::Threading::{AttachThreadInput, GetCurrentThreadId},
    UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow},
};

/// The window that had the keyboard before the hotkey (0 = none).
static PREV: AtomicUsize = AtomicUsize::new(0);

#[cfg(windows)]
fn own(app: &AppHandle) -> usize {
    app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as usize)
}

/// Windows lets only the foreground process take the keyboard. Joining the input queue of the current
/// foreground window for one call is the usual way for a hotkey to get it.
#[cfg(windows)]
fn take_keyboard(own: usize) {
    // SAFETY: plain Win32 calls; handles are only passed back to Windows, which checks them.
    unsafe {
        let (me, fg) = (HWND(own as _), GetForegroundWindow());
        if fg == me {
            return;
        }
        let (theirs, ours) = (GetWindowThreadProcessId(fg, None), GetCurrentThreadId());
        let joined = theirs != 0 && theirs != ours && AttachThreadInput(ours, theirs, true).as_bool();
        let _ = SetForegroundWindow(me);
        if joined {
            let _ = AttachThreadInput(ours, theirs, false);
        }
    }
}

/// The note hotkey.
pub fn hotkey(app: &AppHandle) {
    hotkey_for(app, "hotkey-note");
}

/// A hotkey that needs the keyboard (note, Today): remember the current window, take the keyboard, tell the page with this event.
pub fn hotkey_for(app: &AppHandle, event: &str) {
    // A full-screen app hides Mimi: leave the owner's game or video alone (a ringing alarm still shows).
    if crate::system::fullscreen_now() && !crate::alarms::RINGING.load(Ordering::SeqCst) {
        return;
    }
    #[cfg(windows)]
    {
        // SAFETY: plain query.
        let fg = unsafe { GetForegroundWindow() }.0 as usize;
        let me = own(app);
        if fg != 0 && fg != me {
            PREV.store(fg, Ordering::SeqCst);
        }
        take_keyboard(me);
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_focus();
    }
    let _ = app.emit(event, ());
}

/// The note is done (or cancelled): the keyboard goes back, but only if the owner did not switch windows meanwhile.
#[tauri::command]
pub fn note_release(app: AppHandle) {
    #[cfg(windows)]
    {
        let prev = PREV.swap(0, Ordering::SeqCst);
        // SAFETY: handles are only compared and passed back to Windows, which checks them.
        unsafe {
            if prev != 0 && GetForegroundWindow().0 as usize == own(&app) && IsWindow(Some(HWND(prev as _))).as_bool() {
                let _ = SetForegroundWindow(HWND(prev as _));
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (&app, Ordering::SeqCst, &PREV);
}

/// Test hook: MIMI_TEST_NOTE=1 presses the hotkey by itself 12 s after start.
pub fn spawn_test(app: &AppHandle) {
    if hook!("MIMI_TEST_NOTE").is_some_and(|v| v == "1") {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(12));
            hotkey(&app);
        });
    }
}
