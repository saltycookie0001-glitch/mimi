//! The seam to mimi-core, in the trial's own data folders only (never the installed Mimi's). Language, weather and the
//! to-do list are connected here; alarms and audio by their panel, calendars by the meeting panel. Core events come
//! on its dispatcher thread and are queued to the UI thread.

use crate::events::{self, Ev};
use crate::log::note;
use mimi_core::events::Emit;
use mimi_core::{lang, system, todo, weather};
use serde_json::Value;
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};

/// The longest the saves at exit may take together.
const EXIT_LIMIT: Duration = Duration::from_millis(4500);
/// The same when Windows shuts down: it gives about 5 s, then ends the process.
const SESSION_LIMIT: Duration = Duration::from_millis(3500);
pub(crate) const FOLDER: &str = "com.mimi.island.rust-trial";
/// The prefix of this build's calendar logins in Credential Manager. The dev build keeps its own, so that it never
/// reads or removes those of the installed Mimi ("mimi.google.*", "mimi.calendar.*"). The release sets "".
pub(crate) const CALENDAR_SPACE: &str = "mimi-trial.";
/// The updater is on in a release that sets this to its product version (x.y.z, above the last Tauri release).
/// None: Mimi never asks GitHub and never installs. A debug build and a copy that is not installed stay off anyway.
pub(crate) const UPDATES: Option<&str> = None;
/// The version that Mimi says and that the updater compares.
pub(crate) const VERSION: &str = match UPDATES {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
/// The language choices of the Settings chips, in their order.
const CHOICES: [&str; 4] = ["auto", "en", "ru", "az"];

/// What Home shows from the core.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Glance {
    /// Temperature and icon (see `icon`), None without a place or data.
    pub weather: Option<(i32, i32)>,
    pub open: i32,
    pub done: i32,
}

pub struct Backend {
    /// The data folder and the event sink: what the core's functions take.
    pub dir: PathBuf,
    pub local: PathBuf,
    pub emit: Emit,
    /// One bit for each setting whose last save failed (Pref).
    failed: Cell<u8>,
}

/// The data folder (roaming) and the folder for bulky files (local), as mimi-1.2 has them: its shelf pictures are in
/// the local one. Without LOCALAPPDATA both are the first.
fn folders(roaming: Option<std::ffi::OsString>, local: Option<std::ffi::OsString>) -> Option<(PathBuf, PathBuf)> {
    let dir = PathBuf::from(roaming?).join(FOLDER);
    let local = local.map_or_else(|| dir.clone(), |l| PathBuf::from(l).join(FOLDER));
    Some((dir, local))
}

/// The settings that are written to disk.
#[derive(Clone, Copy, Debug)]
pub enum Pref {
    Theme,
    Lang,
    Place,
    Shelf,
    Breaks,
    Autostart,
    Glance,
}

impl Backend {
    /// `window` is Mimi's own window (the core asks whether another one is full screen).
    pub fn start(window: usize) -> Result<Self, Box<dyn std::error::Error>> {
        let (dir, local) = folders(std::env::var_os("APPDATA"), std::env::var_os("LOCALAPPDATA")).ok_or("APPDATA is not set")?;
        std::fs::create_dir_all(&dir)?;
        // Before anything of the core can look for a login. A made-up run gets names that hold nothing.
        mimi_core::ask::cred::set_calendar_space(if crate::panels::meeting::is_fake() { "mimi-test." } else { CALENDAR_SPACE });
        let emit: Emit = Arc::new(|name, value| {
            // The speaker level (up to 30 a second) wakes nothing: the bars' own clock reads the last one.
            if name == "level" {
                crate::pet::bars::hear(value.as_f64().unwrap_or(0.0) as f32);
                return;
            }
            let name = name.to_owned();
            // Fails only when the loop has ended: the event has no one to go to then.
            let _ = slint::invoke_from_event_loop(move || events::push(Ev::Core(name, value)));
        });
        // Before the first setting is read.
        crate::import::run(&dir);
        lang::load(&dir);
        system::set_window(window);
        todo::spawn(&dir, &emit);
        weather::spawn(&dir, &emit);
        Ok(Self { dir, local, emit, failed: Cell::new(0) })
    }

    /// The saved language choice: 0 auto, 1 EN, 2 RU, 3 AZ.
    pub fn saved_lang(&self) -> i32 {
        let saved = std::fs::read_to_string(self.dir.join("lang")).unwrap_or_default();
        CHOICES.iter().position(|c| *c == saved.trim()).unwrap_or(0) as i32
    }

    /// The saved colour: its id (theme::THEMES).
    pub fn saved_theme(&self) -> String {
        std::fs::read_to_string(self.dir.join("theme")).unwrap_or_default().trim().to_owned()
    }

    /// Remembers how the last save of this setting went; Settings says when one failed.
    pub fn saved(&self, pref: Pref, ok: bool) {
        if !ok {
            crate::log::keep!("save failed: {pref:?}");
        }
        let bit = 1 << pref as u8;
        self.failed.set(if ok { self.failed.get() & !bit } else { self.failed.get() | bit });
    }

    pub fn unsaved(&self) -> bool {
        self.failed.get() != 0
    }

    pub fn save_theme(&self, id: &str) {
        let result = std::fs::write(self.dir.join("theme"), id);
        if let Err(e) = &result {
            note!("theme not saved: {e}");
        }
        self.saved(Pref::Theme, result.is_ok());
    }

    /// The saved "Screenshot shelf" switch; no file: off.
    pub fn saved_shelf_watch(&self) -> bool {
        std::fs::read_to_string(self.dir.join("shelf-watch")).is_ok_and(|s| s.trim() == "on")
    }

    pub fn save_shelf_watch(&self, on: bool) {
        let result = std::fs::write(self.dir.join("shelf-watch"), if on { "on" } else { "off" });
        if let Err(e) = &result {
            note!("shelf switch not saved: {e}");
        }
        self.saved(Pref::Shelf, result.is_ok());
    }

    /// The saved "Break reminder" switch. No file: off, the installed Mimi reminds already.
    pub fn saved_breaks(&self) -> bool {
        std::fs::read_to_string(self.dir.join("breaks")).is_ok_and(|s| s.trim() == "on")
    }

    pub fn save_breaks(&self, on: bool) {
        let result = std::fs::write(self.dir.join("breaks"), if on { "on" } else { "off" });
        if let Err(e) = &result {
            note!("break switch not saved: {e}");
        }
        self.saved(Pref::Breaks, result.is_ok());
    }

    /// The saved "Eyes notice new windows" switch. No file: on, as in mimi-1.2.
    pub fn saved_glance(&self) -> bool {
        !std::fs::read_to_string(self.dir.join("glance")).is_ok_and(|s| s.trim() == "off")
    }

    pub fn save_glance(&self, on: bool) {
        let result = std::fs::write(self.dir.join("glance"), if on { "on" } else { "off" });
        if let Err(e) = &result {
            note!("glance switch not saved: {e}");
        }
        self.saved(Pref::Glance, result.is_ok());
    }

    pub fn save_lang(&self, choice: i32) {
        if let Some(pref) = CHOICES.get(choice as usize) {
            let ok = lang::lang_set(&self.dir, &self.emit, (*pref).to_owned());
            if !ok {
                note!("language not saved");
            }
            self.saved(Pref::Lang, ok);
        }
    }

    /// The words of a choice: 0 EN, 1 RU, 2 AZ. Auto follows the Windows display language.
    pub fn words(choice: i32) -> i32 {
        match choice {
            1..=3 => choice - 1,
            _ => match lang::lang_os() {
                "ru" => 1,
                "az" => 2,
                _ => 0,
            },
        }
    }

    /// The list as it is at start; later days arrive as "today-day".
    pub fn glance(&self) -> Glance {
        let list = serde_json::to_value(todo::today_load()).unwrap_or_default();
        let (open, done) = count(&list);
        Glance { weather: None, open, done }
    }

    /// Call last at exit, or queued events are lost.
    pub fn stop(&self) {
        once(&STOPPED, || {
            let until = Instant::now() + EXIT_LIMIT;
            // No tray, hotkey or hook event may start new work now.
            crate::host::stop(left(until, 500));
            // The order of HOST-DUTIES.md: the phone link and silence first, then the saves.
            quiet(until);
            save_all(until);
            flush_events(until);
        });
    }
}

/// The stop work runs one time: at exit, or when Windows ends the session.
static STOPPED: AtomicBool = AtomicBool::new(false);

fn once(done: &AtomicBool, work: impl FnOnce()) {
    if !done.swap(true, Ordering::SeqCst) {
        work();
    }
}

/// WM_ENDSESSION: the saves first (Windows may end the process at any moment), then the phone link, the sounds and the
/// volume, then the end. Called from the window procedure on the UI thread; it takes nothing from the island.
pub fn end_session() {
    once(&STOPPED, || {
        crate::log::keep!("Windows ends the session");
        let until = Instant::now() + SESSION_LIMIT;
        save_all(until);
        quiet(until);
        crate::host::stop(left(until, 200));
        flush_events(until);
    });
    // Not process::exit: it would run thread destructors while the island may be borrowed. All is saved by now.
    // SAFETY: our own process.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
}

/// What is left of the limit for a step that may take up to `most` ms (a moment at least).
fn left(until: Instant, most: u64) -> Duration {
    until.saturating_duration_since(Instant::now()).min(Duration::from_millis(most)).max(Duration::from_millis(50))
}

/// The phone link, then silence and the volume (300 ms at most).
fn quiet(until: Instant) {
    mimi_core::within(left(until, 300), || {
        mimi_core::shelf::beam::cmd::shutdown();
        true
    });
    crate::panels::alarm::stop_sounds();
}

/// Before the installer of an update starts (it closes Mimi by force): the saves of the exit, with nothing stopped.
/// Blocks: for a worker thread. false: something is not on disk.
pub fn flush_for_update() -> bool {
    let limit = Duration::from_secs(3);
    let shelf = crate::panels::shelf::stop(limit);
    let failed = mimi_core::flush_failed(limit);
    if !failed.is_empty() {
        note!("not saved before the update: {}", failed.join(", "));
    }
    let todo = mimi_core::within(limit, move || mimi_core::todo::today_flush(limit));
    let spotify = mimi_core::within(limit, move || mimi_core::spotify::flush_pending(limit));
    shelf && failed.is_empty() && todo && spotify
}

/// Every save has a time limit, so a lock or a disk that does not answer cannot take the time of the next one.
fn save_all(until: Instant) {
    // A downloaded installer that did not start goes.
    crate::panels::update::stop();
    crate::panels::shelf::stop(left(until, 500));
    // A running conversion ends its engine and takes its temporary files away.
    crate::panels::convert::stop(left(until, 500));
    // No clipboard watch stays, and no made-up meeting.
    crate::panels::meeting::stop();
    // Data that a file did not take: a last save each.
    let failed = mimi_core::flush_failed(left(until, 1500));
    if !failed.is_empty() {
        note!("not saved at exit: {}", failed.join(", "));
    }
    let limit = left(until, 700);
    if !mimi_core::within(limit, move || mimi_core::todo::today_flush(limit)) {
        note!("to-do list not saved at exit");
    }
    // A new Spotify token that the file did not take.
    let limit = left(until, 700);
    if !mimi_core::within(limit, move || mimi_core::spotify::flush_pending(limit)) {
        note!("spotify token not written; a new login will be needed");
    }
}

fn flush_events(until: Instant) {
    // The events get a moment even when the steps before took all the time.
    let ok = mimi_core::events::flush(left(until, 2000).max(Duration::from_millis(300)));
    note!("core flushed ok={ok}");
}

/// Puts one core event into the glance.
pub fn apply(glance: &mut Glance, name: &str, value: &Value) {
    match name {
        "weather" => glance.weather = reading(value),
        "today-day" => (glance.open, glance.done) = count(value),
        _ => {}
    }
}

/// Open and done tasks of a list.
fn count(list: &Value) -> (i32, i32) {
    let tasks = list["doc"]["tasks"].as_array().map_or(&[][..], Vec::as_slice);
    let done = tasks.iter().filter(|t| t["done"].is_string()).count();
    ((tasks.len() - done) as i32, done as i32)
}

fn reading(w: &Value) -> Option<(i32, i32)> {
    Some((w["temp"].as_i64()? as i32, icon(w["code"].as_u64()?, w["is_day"].as_bool()?)))
}

/// The icon of a WMO weather code (weather-util.ts): 0 sun, 1 moon, 2 partly, 3 cloud, 4 fog, 5 rain, 6 snow, 7 thunder.
fn icon(code: u64, day: bool) -> i32 {
    match code {
        0 if !day => 1,
        0 => 0,
        1 | 2 => 2,
        45 | 48 => 4,
        95.. => 7,
        71..=77 | 85 | 86 => 6,
        51.. => 5,
        _ => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_stop_work_runs_one_time() {
        let (done, mut runs) = (AtomicBool::new(false), 0);
        once(&done, || runs += 1);
        once(&done, || runs += 1);
        assert_eq!(runs, 1);
    }

    #[test]
    fn a_failed_save_is_remembered_until_a_save_works() {
        let dir = std::env::temp_dir().join(format!("mimi-pref-{}", std::process::id()));
        // A folder where each file belongs: the write must fail.
        for name in ["theme", "lang"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
        }
        let b = Backend { dir: dir.clone(), local: dir.clone(), emit: Arc::new(|_, _| {}), failed: Cell::new(0) };
        assert!(!b.unsaved());
        b.save_theme("mint");
        assert!(b.unsaved(), "theme");
        b.save_lang(2);
        std::fs::remove_dir(dir.join("theme")).unwrap();
        b.save_theme("mint");
        assert!(b.unsaved(), "the language is still not saved");
        std::fs::remove_dir(dir.join("lang")).unwrap();
        // The same choice again writes it.
        b.save_lang(2);
        assert!(!b.unsaved());
        assert_eq!((b.saved_theme().as_str(), b.saved_lang()), ("mint", 2));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_saved_colour_is_kept_and_no_choice_gives_the_default() {
        use crate::theme::{THEMES, index};
        let dir = std::env::temp_dir().join(format!("mimi-colour-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = Backend { dir: dir.clone(), local: dir.clone(), emit: Arc::new(|_, _| {}), failed: Cell::new(0) };
        assert_eq!(THEMES[index(&b.saved_theme())].id, "night");
        for id in ["cocoa", "white", "night"] {
            b.save_theme(id);
            assert_eq!(THEMES[index(&b.saved_theme())].id, id);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_break_switch_is_off_until_it_is_saved_on() {
        let dir = std::env::temp_dir().join(format!("mimi-breaks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = Backend { dir: dir.clone(), local: dir.clone(), emit: Arc::new(|_, _| {}), failed: Cell::new(0) };
        assert!(!b.saved_breaks());
        b.save_breaks(true);
        assert!(b.saved_breaks() && !b.unsaved());
        b.save_breaks(false);
        assert!(!b.saved_breaks());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn events_fill_the_glance() {
        let mut g = Glance::default();
        apply(&mut g, "today-day", &json!({"doc": {"tasks": [{"done": null}, {"done": "2026-12-25T10:00:00"}, {}]}}));
        apply(&mut g, "weather", &json!({"temp": -4, "code": 73, "is_day": false}));
        assert_eq!(g, Glance { weather: Some((-4, 6)), open: 2, done: 1 });
        apply(&mut g, "weather", &Value::Null);
        assert_eq!(g.weather, None);
    }

    #[test]
    fn icons_follow_the_weather_codes() {
        let day: Vec<i32> = [0, 2, 3, 45, 61, 80, 75, 86, 95].iter().map(|c| icon(*c, true)).collect();
        assert_eq!(day, [0, 2, 3, 4, 5, 5, 6, 6, 7]);
        assert_eq!(icon(0, false), 1);
    }

    #[test]
    fn the_trial_has_its_own_folders_and_the_shelf_the_local_one() {
        let (dir, local) = folders(Some("roaming".into()), Some("local".into())).unwrap();
        assert_eq!((dir, local), (PathBuf::from("roaming").join(FOLDER), PathBuf::from("local").join(FOLDER)));
        assert!(FOLDER.ends_with("rust-trial") && CALENDAR_SPACE == "mimi-trial.");
        assert_eq!(folders(None, None), None);
    }
}
