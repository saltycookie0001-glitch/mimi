//! Mimi's greeting voice. Rust decides whether to speak at this start; the page picks the line
//! for the time of day and plays it (public/voice/*.mp3, AI voice: Google Gemini "Sulafat", see README).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};

/// The Windows "Start with Windows" entry starts Mimi with this argument (lib.rs, autostart init).
pub const AUTOSTART_ARG: &str = "--autostart";
static SAID: AtomicBool = AtomicBool::new(false);

fn file(app: &AppHandle, name: &str) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join(name))
}

pub fn enabled(app: &AppHandle) -> bool {
    file(app, "voice-off").is_none_or(|p| !p.exists())
}

/// Tray switch "Greeting voice". Returns the new state.
pub fn toggle(app: &AppHandle) -> bool {
    let Some(p) = file(app, "voice-off") else { return true };
    if enabled(app) {
        let _ = p.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&p, "");
    } else {
        let _ = std::fs::remove_file(&p);
    }
    enabled(app)
}

/// What to say now, once per run: "intro" at the very first start, "hello" when Windows started
/// Mimi (not after an update restart or a start by hand), else nothing.
#[tauri::command]
pub fn greeting(app: AppHandle) -> Option<&'static str> {
    if SAID.swap(true, Ordering::SeqCst) || !enabled(&app) {
        return None;
    }
    let first = file(&app, "greeted")?;
    if !first.exists() {
        let _ = first.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&first, "");
        return Some("intro");
    }
    std::env::args().any(|a| a == AUTOSTART_ARG).then_some("hello")
}
