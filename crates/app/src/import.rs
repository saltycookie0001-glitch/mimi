//! The one-time import of the choices of the Tauri page (`page-prefs.json`, written by the last Tauri release) into
//! the settings files of this build. It reads only the app's own data folder, so a dev build never sees the installed
//! Mimi's. A setting that has a file already is newer and stays. The source file is only read.

use crate::log::note;
use mimi_shell::prefs::{self, Prefs};
use std::io::Write;
use std::path::Path;

/// Written when everything was taken over; until then the next start tries again.
const DONE: &str = "page-prefs-imported";

pub fn run(dir: &Path) {
    if !matches!(dir.join(DONE).try_exists(), Ok(false)) {
        return;
    }
    let source = dir.join(prefs::FILE);
    let Some(p) = prefs::load(&source) else {
        if source.exists() {
            note!("page-prefs.json is not usable; it is left as it is");
        }
        return;
    };
    let mut all = true;
    for (name, text) in settings(&p) {
        all &= put(dir, name, &text);
    }
    if all {
        put(dir, DONE, "1");
    }
    note!("page prefs imported complete={all}");
}

/// The file of each choice that this build has a setting for, and its text.
// ponytail: eye colour, sounds, yawn, weather effects, seasons, moods, daily, birthday and calendar choices have
// no setting here yet. page-prefs.json stays, so a later build can take them (with a new mark).
fn settings(p: &Prefs) -> Vec<(&'static str, String)> {
    let switch = |on: bool| String::from(if on { "on" } else { "off" });
    let mut list = vec![("lang", p.lang.clone()), ("breaks", switch(p.breaks)), ("shelf-watch", switch(p.shelf)), ("glance", switch(p.glance)), ("focus-length", p.focus_len.to_string())];
    if !p.picks.is_empty()
        && let Ok(json) = serde_json::to_string(&p.picks)
    {
        list.push(("picks", json));
    }
    if !p.convert.is_empty()
        && let Ok(json) = serde_json::to_string(&p.convert)
    {
        list.push(("convert.json", json));
    }
    list
}

/// Writes `name` through a temporary file, but only when there is none yet. False: not written, try again later.
fn put(dir: &Path, name: &str, text: &str) -> bool {
    let to = dir.join(name);
    match to.try_exists() {
        Ok(true) => return true,
        Ok(false) => {}
        Err(_) => return false,
    }
    let tmp = dir.join(format!("{name}.import"));
    let written = std::fs::File::create(&tmp).and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all())).and_then(|()| std::fs::rename(&tmp, &to));
    if let Err(e) = &written {
        note!("{name} not imported: {e}");
        let _ = std::fs::remove_file(&tmp);
    }
    written.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const SOURCE: &str = r#"{"version":1,"prefs":{"mimi.pref.lang":"az","mimi.pref.breaks":"0","mimi.pref.shelf":"1","mimi.pref.glance":"0","mimi.pref.focuslen":"45","mimi.conv.png":"jpg"}}"#;

    fn scratch(name: &str, source: Option<&str>) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mimi-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(s) = source {
            std::fs::write(dir.join(prefs::FILE), s).unwrap();
        }
        dir
    }

    fn read(dir: &Path, name: &str) -> String {
        std::fs::read_to_string(dir.join(name)).unwrap_or_else(|_| "-".into())
    }

    #[test]
    fn the_first_start_takes_the_choices_and_the_next_one_nothing() {
        let dir = scratch("first", Some(SOURCE));
        run(&dir);
        let got = ["lang", "breaks", "shelf-watch", "glance", "focus-length", "convert.json"].map(|n| read(&dir, n));
        assert_eq!(got, ["az", "off", "on", "off", "45", r#"{"png":"jpg"}"#]);
        std::fs::remove_file(dir.join("glance")).unwrap();
        run(&dir);
        assert_eq!(read(&dir, "glance"), "-", "only once");
        assert_eq!(read(&dir, prefs::FILE), SOURCE);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_newer_setting_is_never_overwritten() {
        let dir = scratch("newer", Some(SOURCE));
        std::fs::write(dir.join("lang"), "ru").unwrap();
        std::fs::write(dir.join("breaks"), "on").unwrap();
        run(&dir);
        assert_eq!([read(&dir, "lang"), read(&dir, "breaks"), read(&dir, "glance")], ["ru", "on", "off"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_file_stays_and_a_repaired_one_is_taken_later() {
        let dir = scratch("damaged", Some("{\"version\":1,\"prefs\":{"));
        run(&dir);
        assert_eq!(read(&dir, prefs::FILE), "{\"version\":1,\"prefs\":{");
        assert_eq!([read(&dir, DONE), read(&dir, "lang")], ["-", "-"]);
        std::fs::write(dir.join(prefs::FILE), SOURCE).unwrap();
        run(&dir);
        assert_eq!([read(&dir, DONE), read(&dir, "lang")], ["1", "az"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn no_file_writes_nothing() {
        let dir = scratch("none", None);
        run(&dir);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failed_write_leaves_the_mark_off() {
        let dir = scratch("failed", Some(SOURCE));
        // A folder where the temporary file belongs: that one write fails.
        std::fs::create_dir(dir.join("glance.import")).unwrap();
        run(&dir);
        assert_eq!([read(&dir, DONE), read(&dir, "glance"), read(&dir, "lang")], ["-", "-", "az"]);
        std::fs::remove_dir(dir.join("glance.import")).unwrap();
        run(&dir);
        assert_eq!([read(&dir, DONE), read(&dir, "glance")], ["1", "off"]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
