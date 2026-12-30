//! The language of Rust's own words (tray menu, file dialog). The page owns every other word and sends its choice
//! here (lang_set); "auto" follows the Windows display language. The choice is kept in the `lang` file.

use crate::events::{Emit, send};
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use w62::Win32::Globalization::GetUserDefaultUILanguage;

const AUTO: u8 = 0;
const EN: u8 = 1;
const RU: u8 = 2;
const AZ: u8 = 3;
const LANG_RUSSIAN: u16 = 0x19; // primary language ids, the low 10 bits of a LANGID
const LANG_AZERBAIJANI: u16 = 0x2c; // Latin and Cyrillic Azerbaijani share it (only Latin words exist)
static PREF: AtomicU8 = AtomicU8::new(AUTO);

fn os_lang() -> u8 {
    // SAFETY: no arguments, no pointers.
    let id = unsafe { GetUserDefaultUILanguage() };
    match id & 0x3ff {
        LANG_RUSSIAN => RU,
        LANG_AZERBAIJANI => AZ,
        _ => EN,
    }
}

/// The language in use: the Settings choice, or the Windows one for "auto".
fn current() -> u8 {
    match PREF.load(Ordering::Relaxed) {
        AUTO => os_lang(),
        p => p,
    }
}

fn name(l: u8) -> &'static str {
    match l {
        RU => "ru",
        AZ => "az",
        _ => "en",
    }
}

/// "en", "ru" or "az".
pub fn code() -> &'static str {
    name(current())
}

fn pick(l: u8, en: &'static str, ru: &'static str, az: &'static str) -> &'static str {
    match l {
        RU => ru,
        AZ => az,
        _ => en,
    }
}

/// The English, Russian or Azerbaijani text.
pub fn tr(en: &'static str, ru: &'static str, az: &'static str) -> &'static str {
    pick(current(), en, ru, az)
}

fn parse(s: &str) -> u8 {
    match s.trim() {
        "ru" => RU,
        "az" => AZ,
        "en" => EN,
        _ => AUTO,
    }
}

/// At start: read the saved choice (before the tray is built).
pub fn load(dir: &Path) {
    let saved = std::fs::read_to_string(dir.join("lang")).ok();
    PREF.store(saved.as_deref().map_or(AUTO, parse), Ordering::Relaxed);
}

/// The Windows display language as "ru", "az" or "en" (the page uses it for "Auto").
pub fn lang_os() -> &'static str {
    name(os_lang())
}

/// The page tells Rust the Settings choice: "auto", "en", "ru" or "az".
/// False: the choice works now but could not be written, so it is gone at the next start.
pub fn lang_set(dir: &Path, emit: &Emit, pref: String) -> bool {
    let v = parse(&pref);
    let changed = PREF.swap(v, Ordering::Relaxed) != v;
    // Written also without a change: the same choice again retries a failed save.
    let _ = std::fs::create_dir_all(dir);
    let saved = std::fs::write(dir.join("lang"), if v == AUTO { "auto" } else { name(v) }).is_ok();
    if changed {
        send(emit, "lang-changed", &());
    }
    saved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_words() {
        assert_eq!(parse("ru"), RU);
        assert_eq!(parse(" en\n"), EN);
        assert_eq!(parse("az"), AZ);
        assert_eq!(parse("auto"), AUTO);
        assert_eq!(parse("de"), AUTO);
        assert_eq!([RU, AZ, EN, AUTO].map(name), ["ru", "az", "en", "en"]);
    }

    #[test]
    fn three_words() {
        // pick() is pure: the global choice is not touched, so parallel tests cannot disturb it.
        assert_eq!(pick(EN, "Quit", "Выход", "Çıxış"), "Quit");
        assert_eq!(pick(RU, "Quit", "Выход", "Çıxış"), "Выход");
        assert_eq!(pick(AZ, "Quit", "Выход", "Çıxış"), "Çıxış");
        assert_eq!(pick(AUTO, "Quit", "Выход", "Çıxış"), "Quit");
    }

    #[test]
    fn windows_ids() {
        // the primary id of az-Latn-AZ (0x042C) and az-Cyrl-AZ (0x082C)
        assert_eq!(0x042cu16 & 0x3ff, LANG_AZERBAIJANI);
        assert_eq!(0x082cu16 & 0x3ff, LANG_AZERBAIJANI);
        assert_eq!(0x0419u16 & 0x3ff, LANG_RUSSIAN);
    }
}
