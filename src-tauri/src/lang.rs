//! The language of Rust's own words (tray menu, file dialog). The page owns every other word and sends its choice
//! here (lang_set); "auto" follows the Windows display language. The choice is kept in the `lang` file.

use std::sync::atomic::{AtomicU8, Ordering};
use tauri::{AppHandle, Emitter, Manager};
use w62::Win32::Globalization::GetUserDefaultUILanguage;

const AUTO: u8 = 0;
const EN: u8 = 1;
const RU: u8 = 2;
const LANG_RUSSIAN: u16 = 0x19; // primary language id, the low 10 bits of a LANGID
static PREF: AtomicU8 = AtomicU8::new(AUTO);

fn os_ru() -> bool {
    // SAFETY: no arguments, no pointers.
    let id = unsafe { GetUserDefaultUILanguage() };
    id & 0x3ff == LANG_RUSSIAN
}

pub fn ru() -> bool {
    match PREF.load(Ordering::Relaxed) {
        RU => true,
        EN => false,
        _ => os_ru(),
    }
}

/// The English or the Russian text.
pub fn tr(en: &'static str, ru_text: &'static str) -> &'static str {
    if ru() { ru_text } else { en }
}

fn parse(s: &str) -> u8 {
    match s.trim() {
        "ru" => RU,
        "en" => EN,
        _ => AUTO,
    }
}

/// At start: read the saved choice (before the tray is built).
pub fn load(app: &AppHandle) {
    let saved = app.path().app_config_dir().ok().and_then(|d| std::fs::read_to_string(d.join("lang")).ok());
    PREF.store(saved.as_deref().map_or(AUTO, parse), Ordering::Relaxed);
}

/// The Windows display language as "ru" or "en" (the page uses it for "Auto").
#[tauri::command]
pub fn lang_os() -> &'static str {
    if os_ru() { "ru" } else { "en" }
}

/// The page tells Rust the Settings choice: "auto", "en" or "ru".
#[tauri::command]
pub fn lang_set(app: AppHandle, pref: String) {
    let v = parse(&pref);
    if PREF.swap(v, Ordering::Relaxed) == v {
        return;
    }
    if let Ok(dir) = app.path().app_config_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("lang"), if v == RU { "ru" } else if v == EN { "en" } else { "auto" });
    }
    let _ = app.emit("lang-changed", ());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_words() {
        assert_eq!(parse("ru"), RU);
        assert_eq!(parse(" en\n"), EN);
        assert_eq!(parse("auto"), AUTO);
        assert_eq!(parse("de"), AUTO);
    }
}
