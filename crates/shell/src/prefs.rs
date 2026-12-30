//! The choices the Tauri page kept in WebView2 localStorage, read from the file the last Tauri release writes
//! (see MIGRATION.md). The file is outside input: a size cap, each value checked, a bad value gives that one default.
//!
//! `{"version":1,"prefs":{"mimi.pref.shelf":"0","mimi.conv.png":"jpg"}}` (keys and string values as stored).

use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// The file name in %APPDATA%\com.mimi.island.
pub const FILE: &str = "page-prefs.json";
const MAX_BYTES: u64 = 64 * 1024;
/// eyecolor-table.ts
const EYES: [&str; 6] = ["mint", "sky", "rose", "amber", "lilac", "white"];
/// focus-util.ts
const FOCUS: [u32; 3] = [15, 25, 45];
/// picker-util.ts
const PICKS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefs {
    /// "auto", "en", "ru" or "az". The core's `lang` file holds the same choice and wins when it exists.
    pub lang: String,
    pub eye: String,
    /// Focus session minutes.
    pub focus_len: u32,
    /// "MM-DD" or "".
    pub birthday: String,
    /// Picked colours, newest first, "#RRGGBB".
    pub picks: Vec<String>,
    /// The session count the Kiln was last seen with.
    pub kiln_seen: Option<u32>,
    /// The day ("Y-M-D") the birthday and New Year confetti last ran.
    pub birthday_shown: String,
    pub new_year_shown: String,
    pub shelf: bool,
    pub pcmoods: bool,
    pub daily: bool,
    pub sounds: bool,
    pub yawn: bool,
    pub weather_fx: bool,
    pub glance: bool,
    pub seasons: bool,
    pub breaks: bool,
    /// "Add a Meet link" for a new calendar event.
    pub gcal_meet: bool,
    /// The last choice of "Add to Google Calendar" in the alarm form.
    pub gcal_alarm: bool,
    /// Converter: the last target picked for each source extension.
    pub convert: BTreeMap<String, String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            lang: "auto".into(),
            eye: "mint".into(),
            focus_len: 25,
            birthday: String::new(),
            picks: Vec::new(),
            kiln_seen: None,
            birthday_shown: String::new(),
            new_year_shown: String::new(),
            shelf: true,
            pcmoods: true,
            daily: true,
            sounds: false,
            yawn: true,
            weather_fx: true,
            glance: true,
            seasons: true,
            breaks: true,
            gcal_meet: true,
            gcal_alarm: false,
            convert: BTreeMap::new(),
        }
    }
}

/// The saved choices, or None when there is no usable file (then use `Prefs::default()`).
pub fn load(path: &Path) -> Option<Prefs> {
    if std::fs::metadata(path).ok()?.len() > MAX_BYTES {
        return None;
    }
    parse(&std::fs::read(path).ok()?)
}

pub fn parse(bytes: &[u8]) -> Option<Prefs> {
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let v: Value = serde_json::from_slice(bytes).ok()?;
    if v.get("version")?.as_u64()? != 1 {
        return None;
    }
    Some(from_map(v.get("prefs")?.as_object()?))
}

fn birthday(s: &str) -> bool {
    const DAYS: [u32; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let two = |p: &str| (p.len() == 2 && p.bytes().all(|b| b.is_ascii_digit())).then(|| p.parse::<u32>().ok()).flatten();
    s.split_once('-').and_then(|(m, d)| Some((two(m)?, two(d)?))).is_some_and(|(m, d)| (1..=12).contains(&m) && d >= 1 && d <= DAYS[m as usize - 1])
}

fn hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

fn day(s: &str) -> bool {
    s.len() <= 10 && s.split('-').count() == 3 && s.split('-').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn ext(s: &str) -> bool {
    (1..=8).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn from_map(m: &Map<String, Value>) -> Prefs {
    let mut p = Prefs::default();
    let get = |k: &str| m.get(&format!("mimi.pref.{k}")).and_then(Value::as_str);
    // prefs.ts getBool: "1" is on, "0" is off, anything else is the default.
    for (key, to) in [
        ("shelf", &mut p.shelf),
        ("pcmoods", &mut p.pcmoods),
        ("daily", &mut p.daily),
        ("sounds", &mut p.sounds),
        ("yawn", &mut p.yawn),
        ("wfx", &mut p.weather_fx),
        ("glance", &mut p.glance),
        ("seasons", &mut p.seasons),
        ("breaks", &mut p.breaks),
        ("gcal_meet", &mut p.gcal_meet),
        ("gcal_alarm", &mut p.gcal_alarm),
    ] {
        match get(key) {
            Some("1") => *to = true,
            Some("0") => *to = false,
            _ => {}
        }
    }
    if let Some(v) = get("lang").filter(|v| ["auto", "en", "ru", "az"].contains(v)) {
        p.lang = v.into();
    }
    if let Some(v) = get("eye").filter(|v| EYES.contains(v)) {
        p.eye = v.into();
    }
    if let Some(v) = get("focuslen").and_then(|v| v.parse().ok()).filter(|v| FOCUS.contains(v)) {
        p.focus_len = v;
    }
    if let Some(v) = get("birthday").filter(|v| birthday(v)) {
        p.birthday = v.into();
    }
    if let Some(list) = get("picks").and_then(|v| serde_json::from_str::<Vec<Value>>(v).ok()) {
        p.picks = list.iter().filter_map(Value::as_str).filter(|c| hex(c)).take(PICKS).map(String::from).collect();
    }
    p.kiln_seen = get("kiln_n").and_then(|v| v.parse().ok());
    if let Some(v) = get("bdayshown").filter(|v| day(v)) {
        p.birthday_shown = v.into();
    }
    if let Some(v) = get("nyshown").filter(|v| day(v)) {
        p.new_year_shown = v.into();
    }
    p.convert =
        m.iter().filter_map(|(k, v)| Some((k.strip_prefix("mimi.conv.")?, v.as_str()?))).filter(|(from, to)| ext(from) && ext(to)).map(|(from, to)| (from.to_string(), to.to_string())).collect();
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(prefs: &str) -> Prefs {
        parse(format!(r#"{{"version":1,"prefs":{prefs}}}"#).as_bytes()).unwrap()
    }

    #[test]
    fn stored_values_are_read() {
        let p = file(
            r##"{"mimi.pref.shelf":"0","mimi.pref.sounds":"1","mimi.pref.lang":"az","mimi.pref.eye":"rose","mimi.pref.focuslen":"45","mimi.pref.birthday":"02-29","mimi.pref.picks":"[\"#FF8A65\",\"#000000\"]","mimi.pref.kiln_n":"12","mimi.pref.nyshown":"2027-1-1","mimi.conv.png":"jpg"}"##,
        );
        assert!(!p.shelf && p.sounds && p.seasons);
        assert_eq!((p.lang.as_str(), p.eye.as_str(), p.focus_len, p.birthday.as_str(), p.kiln_seen), ("az", "rose", 45, "02-29", Some(12)));
        assert_eq!(p.picks, ["#FF8A65", "#000000"]);
        assert_eq!(p.new_year_shown, "2027-1-1");
        assert_eq!(p.convert.get("png").map(String::as_str), Some("jpg"));
    }

    #[test]
    fn a_bad_value_gives_that_default_only() {
        let p = file(
            r#"{"mimi.pref.shelf":false,"mimi.pref.sounds":"yes","mimi.pref.lang":"de","mimi.pref.eye":"red","mimi.pref.focuslen":"26","mimi.pref.birthday":"02-30","mimi.pref.picks":"[\"red\",1]","mimi.pref.kiln_n":"-1","mimi.conv.../x":"jpg","mimi.conv.png":"<b>","mimi.pref.daily":"0","other":"1"}"#,
        );
        assert_eq!(p, Prefs { daily: false, ..Prefs::default() });
        assert_eq!(file(r#"{"mimi.pref.birthday":"+1-05","mimi.pref.picks":"{}"}"#), Prefs::default());
    }

    #[test]
    fn no_usable_file_gives_none() {
        for bad in ["", "[]", "{}", r#"{"version":2,"prefs":{}}"#, r#"{"version":1,"prefs":[]}"#] {
            assert!(parse(bad.as_bytes()).is_none(), "{bad}");
        }
        assert!(parse(&vec![b' '; 70_000]).is_none());
        assert!(load(Path::new("Z:\\no\\such\\page-prefs.json")).is_none());
    }
}
