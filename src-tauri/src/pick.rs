//! Colour picker, native path (used by Ctrl+Alt+C and when the browser eyedropper cannot start).
//! While picking, Mimi reads the colour under the cursor 20 times a second (a plain GDI read of the
//! screen, no capture, no input hook) and sends it to the page. Enter picks it and Escape cancels:
//! both are registered as global keys only for the time of the pick, so no other program sees them.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcut, GlobalShortcutExt, Shortcut};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

static BUSY: AtomicBool = AtomicBool::new(false);
/// 0 = nothing, 1 = pick, 2 = cancel
static KEY: AtomicU8 = AtomicU8::new(0);
const MAX_SECS: u64 = 60;

/// "#RRGGBB" from a GDI COLORREF (0x00BBGGRR). CLR_INVALID (all bits set) gives None.
pub fn hex_of(c: u32) -> Option<String> {
    (c != u32::MAX).then(|| format!("#{:02X}{:02X}{:02X}", c & 0xff, (c >> 8) & 0xff, (c >> 16) & 0xff))
}

fn color_at_cursor() -> Option<String> {
    let mut pt = POINT::default();
    // SAFETY: plain Win32 reads; the screen DC is released at once.
    unsafe {
        GetCursorPos(&mut pt).ok()?;
        let dc = GetDC(None);
        if dc.is_invalid() {
            return None;
        }
        let c = GetPixel(dc, pt.x, pt.y);
        ReleaseDC(None, dc);
        hex_of(c.0)
    }
}

/// The two global keys, as the shortcut handler in lib.rs needs them.
pub fn keys() -> (Shortcut, Shortcut) {
    (Shortcut::new(None, Code::Enter), Shortcut::new(None, Code::Escape))
}

/// Ctrl+Alt+C: the page starts the picker (not while a full-screen app has the screen).
pub fn hotkey(app: &AppHandle) {
    if !crate::system::fullscreen_now() || crate::alarms::RINGING.load(Ordering::SeqCst) {
        let _ = app.emit("hotkey-pick", ());
    }
}

/// Test hook: MIMI_TEST_PICK=1 presses Ctrl+Alt+C 12 s after start and Enter 3 s later.
pub fn spawn_test(app: &AppHandle) {
    if hook!("MIMI_TEST_PICK").is_some_and(|v| v == "1") {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(12));
            hotkey(&app);
            std::thread::sleep(Duration::from_secs(3));
            pressed(true);
        });
    }
}

/// Called by the shortcut handler for Enter (true) and Escape (false).
pub fn pressed(enter: bool) {
    KEY.store(if enter { 1 } else { 2 }, Ordering::SeqCst);
}

#[tauri::command]
pub fn pick_cancel() {
    if BUSY.load(Ordering::SeqCst) {
        KEY.store(2, Ordering::SeqCst);
    }
}

/// One pick. Whatever ends it (a pick, Esc, the time limit, even a panic), dropping this gives Enter and Esc
/// back to the other programs, clears BUSY and tells the page.
struct Session {
    app: AppHandle,
    picked: Option<String>,
}

impl Session {
    fn set_picked(&mut self, hex: Option<String>) {
        self.picked = hex;
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let (enter, esc) = keys();
        let gs = self.app.global_shortcut();
        for k in [enter, esc] {
            if gs.unregister(k).is_err() {
                let _ = gs.unregister(k); // one more try
            }
        }
        BUSY.store(false, Ordering::SeqCst);
        let _ = self.app.emit("pick-done", self.picked.take());
    }
}

/// Starts the native pick. Events: "pick-live" (hex under the cursor), "pick-done" (hex or null).
#[tauri::command]
pub fn pick_start(app: AppHandle) -> Result<(), String> {
    // The hotkey plugin may be missing (another program owned the keys at start): then there is nothing to register with.
    if app.try_state::<GlobalShortcut<tauri::Wry>>().is_none() {
        return Err("Hotkeys are not available on this PC.".into());
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("Already picking.".into());
    }
    let mut session = Session { app: app.clone(), picked: None }; // from here on, every exit gives the keys back
    let (enter, esc) = keys();
    let gs = app.global_shortcut();
    if gs.register(enter).is_err() || gs.register(esc).is_err() {
        drop(session);
        return Err("Another program uses the Enter or Esc key right now.".into());
    }
    KEY.store(0, Ordering::SeqCst);
    let spawned = std::thread::Builder::new().name("mimi-pick".into()).spawn(move || {
        let (start, mut last) = (Instant::now(), String::new());
        loop {
            std::thread::sleep(Duration::from_millis(50));
            let now = color_at_cursor().unwrap_or_default();
            match KEY.swap(0, Ordering::SeqCst) {
                1 => {
                    session.set_picked((!now.is_empty()).then_some(now));
                    break;
                }
                2 => break,
                _ => {}
            }
            if start.elapsed() > Duration::from_secs(MAX_SECS) {
                break;
            }
            if now != last {
                let _ = session.app.emit("pick-live", &now);
                last = now;
            }
        }
        // session drops here: keys released, BUSY cleared, "pick-done" sent
    });
    // If the thread could not start, its closure (and the session in it) was dropped: the keys are free again.
    spawned.map(|_| ()).map_err(|_| "Could not start the picker.".to_string())
}

#[cfg(test)]
mod tests {
    use super::hex_of;

    #[test]
    fn colorref_is_blue_green_red() {
        assert_eq!(hex_of(0x0065_8AFF).as_deref(), Some("#FF8A65")); // R=FF G=8A B=65
        assert_eq!(hex_of(0).as_deref(), Some("#000000"));
        assert_eq!(hex_of(0x00FF_FFFF).as_deref(), Some("#FFFFFF"));
        assert_eq!(hex_of(u32::MAX), None, "CLR_INVALID");
    }
}
