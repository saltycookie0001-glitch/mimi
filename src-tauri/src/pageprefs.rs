//! The page's choices (localStorage) as page-prefs.json in the app data folder, for the native Mimi (its reader: prefs.rs).
//! The page sends them at start and after each change (src/prefs-export.ts). Only the keys of MIGRATION.md are written,
//! each with a value the reader accepts: no free text, so never a secret or a token.

use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

const FILE: &str = "page-prefs.json";
/// The reader refuses a larger file.
const MAX_BYTES: usize = 64 * 1024;
const SWITCHES: [&str; 11] = ["shelf", "pcmoods", "daily", "sounds", "yawn", "wfx", "glance", "seasons", "breaks", "gcal_meet", "gcal_alarm"];

#[derive(Serialize)]
struct Export<'a> {
    version: u32,
    prefs: &'a BTreeMap<&'a str, &'a str>,
}

fn birthday(s: &str) -> bool {
    const DAYS: [u32; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let two = |p: &str| (p.len() == 2 && p.bytes().all(|b| b.is_ascii_digit())).then(|| p.parse::<u32>().ok()).flatten();
    s.split_once('-').and_then(|(m, d)| Some((two(m)?, two(d)?))).is_some_and(|(m, d)| (1..=12).contains(&m) && d >= 1 && d <= DAYS[m as usize - 1])
}

/// The colours the reader keeps from a JSON list: the good "#RRGGBB" ones, at most 8. None: not a list.
fn picks(s: &str) -> Option<String> {
    let hex = |c: &&str| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b));
    let list: Vec<serde_json::Value> = serde_json::from_str(s).ok()?;
    let good: Vec<&str> = list.iter().filter_map(serde_json::Value::as_str).filter(hex).take(8).collect();
    serde_json::to_string(&good).ok()
}

/// "Y-M-D".
fn day(s: &str) -> bool {
    s.len() <= 10 && s.split('-').count() == 3 && s.split('-').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn ext(s: &str) -> bool {
    (1..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// A listed key with a value of its own shape.
fn allowed(key: &str, v: &str) -> bool {
    if let Some(from) = key.strip_prefix("mimi.conv.") {
        return ext(from) && ext(v);
    }
    match key.strip_prefix("mimi.pref.") {
        Some(k) if SWITCHES.contains(&k) => v == "0" || v == "1",
        Some("lang") => ["auto", "en", "ru", "az"].contains(&v),
        Some("eye") => ["mint", "sky", "rose", "amber", "lilac", "white"].contains(&v),
        Some("focuslen") => ["15", "25", "45"].contains(&v),
        Some("birthday") => birthday(v),
        Some("kiln_n") => v.parse::<u32>().is_ok(),
        Some("bdayshown" | "nyshown") => day(v),
        _ => false,
    }
}

/// Writes the allowed entries through a temporary file and a rename; the others are left out.
fn export(dir: &Path, prefs: &BTreeMap<String, String>) -> Result<(), String> {
    let colours = prefs.get("mimi.pref.picks").and_then(|v| picks(v));
    let mut kept: BTreeMap<&str, &str> = prefs.iter().filter(|(k, v)| allowed(k, v)).map(|(k, v)| (k.as_str(), v.as_str())).collect();
    if let Some(colours) = &colours {
        kept.insert("mimi.pref.picks", colours); // bad colours are dropped one by one, as the reader does
    }
    let json = serde_json::to_vec(&Export { version: 1, prefs: &kept }).map_err(|e| e.to_string())?;
    if json.len() > MAX_BYTES {
        return Err("too many choices".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("page-prefs.json.tmp");
    let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    f.write_all(&json).and_then(|_| f.sync_all()).map_err(|e| e.to_string())?;
    drop(f);
    std::fs::rename(&tmp, dir.join(FILE)).map_err(|e| e.to_string())
}

/// A failure does not reach the owner: the app goes on, and the next change tries again.
#[tauri::command(async)]
pub fn page_prefs_save(app: AppHandle, prefs: BTreeMap<String, String>) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    export(&dir, &prefs).inspect_err(|e| eprintln!("mimi: page-prefs.json is not saved ({e})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(json: &str) -> BTreeMap<String, String> {
        serde_json::from_str(json).unwrap()
    }

    fn exported(name: &str, prefs: &str) -> serde_json::Value {
        let d = std::env::temp_dir().join(format!("mimi-prefs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        export(&d, &map(prefs)).unwrap();
        export(&d, &map(prefs)).unwrap(); // a second write replaces the file
        let v = serde_json::from_slice(&std::fs::read(d.join(FILE)).unwrap()).unwrap();
        assert!(!d.join("page-prefs.json.tmp").exists());
        let _ = std::fs::remove_dir_all(d);
        v
    }

    /// The sample of the reader's test stored_values_are_read (native crates/shell/src/prefs.rs): all of it is written as it is.
    #[test]
    fn the_readers_sample_is_written_whole() {
        let sample = r##"{"mimi.pref.shelf":"0","mimi.pref.sounds":"1","mimi.pref.lang":"az","mimi.pref.eye":"rose","mimi.pref.focuslen":"45","mimi.pref.birthday":"02-29","mimi.pref.picks":"[\"#FF8A65\",\"#000000\"]","mimi.pref.kiln_n":"12","mimi.pref.nyshown":"2027-1-1","mimi.conv.png":"jpg"}"##;
        let v = exported("sample", sample);
        assert_eq!(v["version"], 1);
        assert_eq!(v["prefs"], serde_json::from_str::<serde_json::Value>(sample).unwrap());
    }

    /// The reader's bad sample (without its non-string value, which the command refuses), plus keys that must never leave.
    #[test]
    fn only_listed_keys_with_good_values_are_written() {
        let bad = r#"{"mimi.pref.sounds":"yes","mimi.pref.lang":"de","mimi.pref.eye":"red","mimi.pref.focuslen":"26","mimi.pref.birthday":"02-30","mimi.pref.picks":"[\"red\"]","mimi.pref.kiln_n":"-1","mimi.conv.../x":"jpg","mimi.conv.png":"<b>","mimi.pref.daily":"0","other":"1","mimi.pref.os_lang":"en","mimi.pref.token":"1","refresh_token":"abc"}"#;
        assert_eq!(exported("bad", bad)["prefs"], serde_json::json!({ "mimi.pref.daily": "0", "mimi.pref.picks": "[]" }));
    }

    #[test]
    fn only_the_bad_colour_is_dropped() {
        let mixed = r##"{"mimi.pref.picks":"[\"#FF8A65\",\"red\",5,\"#000000\"]"}"##;
        assert_eq!(exported("mixed", mixed)["prefs"]["mimi.pref.picks"], r##"["#FF8A65","#000000"]"##);
        let nine = format!(r#"{{"mimi.pref.picks":"[{}]"}}"#, [r##"\"#000000\""##; 9].join(","));
        let kept = exported("nine", &nine)["prefs"]["mimi.pref.picks"].as_str().map(|s| s.matches('#').count());
        assert_eq!(kept, Some(8));
        assert_eq!(exported("not-a-list", r#"{"mimi.pref.picks":"red"}"#)["prefs"], serde_json::json!({}));
    }

    #[test]
    fn too_much_is_refused() {
        let many: BTreeMap<String, String> = (0..5000).map(|n| (format!("mimi.conv.{n}"), "jpg".to_string())).collect();
        assert!(export(&std::env::temp_dir().join("mimi-prefs-never"), &many).is_err());
    }
}
