//! Mimi's greeting voice. Rust decides whether to speak at this start; the page picks the line
//! for the time of day and plays it (public/voice/*.mp3, AI voice: Google Gemini "Sulafat", see README).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The Windows "Start with Windows" entry starts Mimi with this argument (lib.rs, autostart init).
pub const AUTOSTART_ARG: &str = "--autostart";
static SAID: AtomicBool = AtomicBool::new(false);

fn file(dir: &Path, name: &str) -> Option<PathBuf> {
    Some(dir.join(name))
}

pub fn enabled(dir: &Path) -> bool {
    file(dir, "voice-off").is_none_or(|p| !p.exists())
}

/// Tray switch "Greeting voice". Returns the new state.
pub fn toggle(dir: &Path) -> bool {
    let Some(p) = file(dir, "voice-off") else { return true };
    if enabled(dir) {
        let _ = p.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&p, "");
    } else {
        let _ = std::fs::remove_file(&p);
    }
    enabled(dir)
}

/// What to say now, once per run: "intro" at the very first start, "hello" when Windows started
/// Mimi (not after an update restart or a start by hand), else nothing.
/// Call tour::spawn and whatsnew::spawn first: this writes the marker they read.
pub fn greeting(dir: &Path) -> Option<&'static str> {
    if SAID.swap(true, Ordering::SeqCst) || !enabled(dir) {
        return None;
    }
    let first = file(dir, "greeted")?;
    if !first.exists() {
        let _ = first.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&first, "");
        return Some("intro");
    }
    std::env::args().any(|a| a == AUTOSTART_ARG).then_some("hello")
}
