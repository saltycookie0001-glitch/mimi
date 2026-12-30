//! Listening stats: how long music played today and which song led, kept on this PC only (stats.json in the
//! config folder). media.rs calls feed() on every change; one thread adds the playing time every 5 s.
//! Titles come from the player: they are cleaned and cut, never logged, never sent anywhere.

use crate::datafile::{self, Saver};
use crate::media::MediaInfo;
use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const TICK_S: u64 = 5;
/// A tick adds at most this much: a PC that slept must not count the hours.
const TICK_CAP: u64 = 6;
const SONGS_MAX: usize = 300;
const DAYS_KEEP: usize = 14;
const RECAP_MIN_S: u64 = 600;
const SHOW_MIN_S: u64 = 60;
const SAVE_EVERY: Duration = Duration::from_secs(60);

#[derive(Clone, Serialize, Deserialize, Default, Debug, PartialEq)]
pub struct Top {
    title: String,
    artist: String,
    secs: u64,
}

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
struct Today {
    date: String,
    total: u64,
    /// ("title\u{1f}artist", seconds) in the order they were first heard.
    songs: Vec<(String, u64)>,
}

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
struct Day {
    date: String,
    total: u64,
    top: Option<Top>,
}

#[derive(Default, Serialize, Deserialize, Debug)]
#[serde(default)]
struct Data {
    today: Today,
    days: Vec<Day>,
    last_greet: String,
    last_recap: String,
}

fn top_of(songs: &[(String, u64)]) -> Option<Top> {
    let mut best: Option<&(String, u64)> = None;
    for s in songs {
        if best.is_none_or(|b| s.1 > b.1) {
            best = Some(s); // strictly more: on a tie the song heard first stays
        }
    }
    let (key, secs) = best?;
    let (title, artist) = key.split_once('\u{1f}').unwrap_or((key, ""));
    Some(Top { title: title.into(), artist: artist.into(), secs: *secs })
}

impl Data {
    /// A new local day: today goes into the list (when it had music) and a fresh day starts.
    fn roll(&mut self, date: &str) {
        if self.today.date == date {
            return;
        }
        if !self.today.date.is_empty() && self.today.total > 0 {
            let t = std::mem::take(&mut self.today);
            self.days.push(Day { top: top_of(&t.songs), date: t.date, total: t.total });
            let extra = self.days.len().saturating_sub(DAYS_KEEP);
            self.days.drain(..extra);
        }
        self.today = Today { date: date.into(), ..Default::default() };
    }

    /// What was counted while the file could not be read joins it: the seconds add up, the days of the file stay, and
    /// the later greet and recap dates win.
    fn join(&mut self, memory: Data) {
        for day in memory.days {
            if day.date == self.today.date {
                self.today.total += day.total;
            } else if let Some(d) = self.days.iter_mut().find(|d| d.date == day.date) {
                d.total += day.total;
            } else {
                self.days.push(day);
            }
        }
        if !memory.today.date.is_empty() {
            self.roll(&memory.today.date);
            self.today.total += memory.today.total;
            for (key, secs) in memory.today.songs {
                match self.today.songs.iter_mut().find(|s| s.0 == key) {
                    Some(s) => s.1 += secs,
                    None => self.today.songs.push((key, secs)),
                }
            }
        }
        self.days.sort_by(|a, b| a.date.cmp(&b.date));
        let extra = self.days.len().saturating_sub(DAYS_KEEP);
        self.days.drain(..extra);
        self.last_greet = std::mem::take(&mut self.last_greet).max(memory.last_greet);
        self.last_recap = std::mem::take(&mut self.last_recap).max(memory.last_recap);
    }

    /// `key` is empty for a song with no name: the total grows, the song list does not.
    fn add(&mut self, date: &str, key: &str, secs: u64) {
        self.roll(date);
        self.today.total += secs;
        if key.is_empty() {
            return;
        }
        if let Some(s) = self.today.songs.iter_mut().find(|s| s.0 == key) {
            s.1 += secs;
            return;
        }
        if self.today.songs.len() >= SONGS_MAX
            && let Some(i) = self.today.songs.iter().enumerate().min_by_key(|(_, s)| s.1).map(|(i, _)| i)
        {
            self.today.songs.remove(i);
        }
        self.today.songs.push((key.into(), secs));
    }

    fn yesterday(&self, date: &str) -> Option<Top> {
        let y = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?.pred_opt()?.format("%Y-%m-%d").to_string();
        self.days.iter().rev().find(|d| d.date == y)?.top.clone()
    }

    /// Does not mark the hello as given: the page does that (ack) once the notice really showed.
    fn brief(&mut self, date: &str) -> Brief {
        self.roll(date);
        Brief { greet: self.last_greet != date, yesterday: self.yesterday(date), today_total: self.today.total }
    }

    fn ack(&mut self, date: &str, what: &str) {
        match what {
            "greet" => self.last_greet = date.into(),
            "recap" => self.last_recap = date.into(),
            _ => {}
        }
    }

    fn recap(&mut self, date: &str, force: bool) -> Option<Recap> {
        self.roll(date);
        let total = self.today.total;
        if force {
            if total < SHOW_MIN_S {
                return None;
            }
        } else if total < RECAP_MIN_S || self.last_recap == date {
            return None;
        }
        Some(Recap { total, top: top_of(&self.today.songs) })
    }
}

/// The file text as data; a file that cannot be read gives an empty start (and true: keep the bad file as .bak).
fn parse(text: &str) -> (Data, bool) {
    match serde_json::from_str::<Data>(text) {
        Ok(d) => (d, false),
        Err(_) => (Data::default(), true),
    }
}

/// One line of player text: no control characters, at most 120 characters.
fn clean(s: &str) -> String {
    // Control characters and the bidi overrides (they could reorder the notice text) become spaces.
    s.chars().map(|c| if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { ' ' } else { c }).take(120).collect::<String>().trim().to_string()
}

fn key_of(title: &str, artist: &str) -> String {
    let t = clean(title);
    if t.is_empty() || t.eq_ignore_ascii_case("unknown") {
        return String::new();
    }
    format!("{t}\u{1f}{}", clean(artist))
}

fn tick_secs(elapsed: Duration) -> u64 {
    (elapsed.as_secs_f64().round() as u64).min(TICK_CAP)
}

#[derive(Serialize, Debug)]
pub struct Brief {
    greet: bool,
    yesterday: Option<Top>,
    today_total: u64,
}

#[derive(Serialize, Debug)]
pub struct Recap {
    total: u64,
    top: Option<Top>,
}

static DATA: Mutex<Option<Data>> = Mutex::new(None);
static PATH: OnceLock<PathBuf> = OnceLock::new();
/// The file that could not be read at the start: this run counts in memory until it can.
static HELD: OnceLock<PathBuf> = OnceLock::new();
/// What plays now: (song key, playing). Set by media.rs.
static NOW: Mutex<(String, bool)> = Mutex::new((String::new(), false));

fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

/// media.rs calls this on every change of the media session.
pub fn feed(now: &Option<MediaInfo>) {
    let v = now.as_ref().map(|m| (key_of(&m.title, &m.artist), m.playing)).unwrap_or_default();
    *NOW.lock().unwrap_or_else(|e| e.into_inner()) = v;
}

static SAVER: Saver = Saver::new("stats-save", datafile::replace);
/// Seconds were counted that no save has taken yet (the timed save runs once a minute).
static UNPUT: AtomicBool = AtomicBool::new(false);

pub(crate) fn waiting() -> bool {
    UNPUT.load(Ordering::SeqCst) || SAVER.waiting() || SAVER.failing()
}

/// At exit: tries until what is not on disk is written or `limit` has passed.
pub fn flush_pending(limit: Duration) -> bool {
    datafile::repeat(limit, || {
        adopt();
        if UNPUT.load(Ordering::SeqCst) {
            with(|_| ((), true));
        }
        SAVER.flush_within(Duration::ZERO) && !SAVER.failing()
    })
}

/// None: the file cannot be read, or it is damaged and cannot move aside. Neither may be written over.
fn open(path: &Path) -> Option<Data> {
    let (data, bad) = match std::fs::read_to_string(path) {
        Ok(t) => parse(&t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Data::default(), false),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => (Data::default(), true), // not UTF-8: damaged
        Err(_) => return None,
    };
    (!bad || std::fs::rename(path, path.with_extension("bak")).is_ok()).then_some(data)
}

/// The file that was held can be read now: what was counted meanwhile joins it, and it is written.
fn adopt() {
    let (None, Some(path)) = (PATH.get(), HELD.get()) else { return };
    let Some(mut data) = open(path) else { return };
    let mut g = DATA.lock().unwrap_or_else(|e| e.into_inner());
    if PATH.get().is_some() {
        return; // another thread was first
    }
    if let Some(memory) = g.take() {
        data.join(memory);
    }
    if SAVER.failing()
        && let Ok(text) = serde_json::to_string(&data)
    {
        SAVER.put(path, text);
    }
    *g = Some(data);
    let _ = PATH.set(path.clone());
    drop(g);
    SAVER.flush();
}

/// Run `f` on the data and save when it says so.
fn with<T>(f: impl FnOnce(&mut Data) -> (T, bool)) -> T {
    let mut g = DATA.lock().unwrap_or_else(|e| e.into_inner());
    let d = g.get_or_insert_with(Data::default);
    let (out, changed) = f(d);
    if changed
        && let Some(path) = PATH.get()
        && let Ok(text) = serde_json::to_string(d)
    {
        SAVER.put(path, text);
        UNPUT.store(false, Ordering::SeqCst);
    }
    if changed && PATH.get().is_none() && HELD.get().is_some() {
        SAVER.hold(); // under the lock, so that adopt() cannot come between
    }
    drop(g);
    if changed {
        SAVER.flush();
    }
    out
}

pub fn spawn(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join("stats.json");
    match open(&path) {
        Some(data) => {
            *DATA.lock().unwrap_or_else(|e| e.into_inner()) = Some(data);
            let _ = PATH.set(path);
        }
        None => {
            let _ = HELD.set(path);
        }
    }
    // Test hook: MIMI_STATS_TEST="Title|Artist" plays that song (no sound) and counts it every second.
    let test = hook!("MIMI_STATS_TEST");
    if let Some(t) = &test {
        let (title, artist) = t.split_once('|').unwrap_or((t, ""));
        *NOW.lock().unwrap_or_else(|e| e.into_inner()) = (key_of(title, artist), true);
    }
    std::thread::spawn(move || {
        let (mut last, mut saved) = (Instant::now(), Instant::now());
        let mut key = String::new();
        loop {
            std::thread::sleep(Duration::from_secs(if test.is_some() { 1 } else { TICK_S }));
            adopt();
            let secs = tick_secs(last.elapsed());
            last = Instant::now();
            let (k, playing) = NOW.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let new_song = k != key;
            key = k.clone();
            if !playing {
                continue;
            }
            let due = new_song || saved.elapsed() >= SAVE_EVERY;
            with(|d| {
                ((), {
                    d.add(&today(), &k, secs);
                    UNPUT.store(true, Ordering::SeqCst); // under the data lock; a due save takes it at once
                    due
                })
            });
            if due {
                saved = Instant::now();
            }
        }
    });
}
pub fn stats_brief() -> Brief {
    with(|d| (d.brief(&today()), false))
}

/// force: a click, numbers for today at any time; else only after 10 minutes of music and once a day (see stats_ack).
pub fn stats_recap(force: bool) -> Option<Recap> {
    with(|d| (d.recap(&today(), force), false))
}

/// The page showed the notice: "greet" or "recap" is done for today.
pub fn stats_ack(what: String) {
    with(|d| {
        ((), {
            d.ack(&today(), &what);
            true
        })
    });
}

/// Seconds of music today (cheap; for the Music tile).
pub fn stats_today() -> u64 {
    with(|d| {
        d.roll(&today());
        (d.today.total, false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const D1: &str = "2026-12-15";
    const D2: &str = "2026-12-16";

    #[test]
    fn memory_joins_the_file_that_was_held() {
        let mut file = Data::default();
        file.add(D1, "A\u{1f}x", 700);
        file.last_greet = D1.into();
        let mut memory = Data::default();
        memory.add(D2, "B\u{1f}y", 5);
        memory.last_greet = D2.into();
        file.join(memory);
        assert_eq!((file.today.date.as_str(), file.today.total, file.last_greet.as_str()), (D2, 5, D2));
        assert_eq!((file.days[0].date.as_str(), file.days[0].total), (D1, 700), "the old day stays");
    }

    #[test]
    fn a_tick_never_counts_more_than_six_seconds() {
        assert_eq!(tick_secs(Duration::from_millis(4990)), 5);
        assert_eq!(tick_secs(Duration::from_secs(3600)), 6, "a PC that slept");
    }

    #[test]
    fn time_adds_up_per_song_and_the_first_heard_wins_a_tie() {
        let mut d = Data::default();
        d.add(D1, "A\u{1f}x", 5);
        d.add(D1, "B\u{1f}y", 5);
        d.add(D1, "", 5); // no name: total only
        assert_eq!(d.today.total, 15);
        assert_eq!(top_of(&d.today.songs).unwrap().title, "A", "tie: A was heard first");
        d.add(D1, "B\u{1f}y", 1);
        let t = top_of(&d.today.songs).unwrap();
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.secs), ("B", "y", 6));
        assert_eq!(top_of(&[]), None);
    }

    #[test]
    fn a_new_day_archives_the_old_one() {
        let mut d = Data::default();
        d.add(D1, "A\u{1f}x", 700);
        d.add(D2, "B\u{1f}y", 5);
        assert_eq!((d.today.date.as_str(), d.today.total), (D2, 5));
        assert_eq!(d.days.len(), 1);
        assert_eq!((d.days[0].date.as_str(), d.days[0].total, d.days[0].top.as_ref().unwrap().title.as_str()), (D1, 700, "A"));
        assert_eq!(d.yesterday(D2).unwrap().title, "A");
        assert!(d.yesterday("2026-12-17").is_none(), "only the day before counts");
        let mut empty = Data::default();
        empty.roll(D1);
        empty.roll(D2);
        assert!(empty.days.is_empty(), "a day without music is not kept");
    }

    #[test]
    fn only_fourteen_days_and_three_hundred_songs_are_kept() {
        let mut d = Data::default();
        for i in 1..=20 {
            d.add(&format!("2026-11-{i:02}"), "A\u{1f}x", 10);
        }
        d.roll("2026-12-01");
        assert_eq!(d.days.len(), DAYS_KEEP);
        assert_eq!(d.days[0].date, "2026-11-07");
        let mut d = Data::default();
        for i in 0..SONGS_MAX {
            d.add(D1, &format!("S{i}\u{1f}"), 10 + i as u64);
        }
        d.add(D1, "New\u{1f}", 3);
        assert_eq!(d.today.songs.len(), SONGS_MAX);
        assert!(!d.today.songs.iter().any(|s| s.0 == "S0\u{1f}"), "the smallest went");
        assert!(d.today.songs.iter().any(|s| s.0 == "New\u{1f}"));
    }

    #[test]
    fn the_hello_comes_once_a_day() {
        let mut d = Data::default();
        d.add(D1, "A\u{1f}x", 30);
        let b = d.brief(D2);
        assert!(b.greet);
        assert_eq!(b.yesterday.unwrap().title, "A");
        assert!(d.brief(D2).greet, "not shown yet: it stays due");
        d.ack(D2, "greet");
        assert!(!d.brief(D2).greet, "shown: once a day");
        assert!(d.brief("2026-12-17").greet);
    }

    #[test]
    fn the_recap_needs_ten_minutes_and_comes_once() {
        let mut d = Data::default();
        d.add(D2, "A\u{1f}x", 599);
        assert!(d.recap(D2, false).is_none());
        assert!(d.recap(D2, true).is_some(), "a click shows the numbers");
        d.add(D2, "A\u{1f}x", 1);
        assert_eq!(d.recap(D2, false).unwrap().total, 600);
        assert!(d.recap(D2, false).is_some(), "not shown yet: it stays due");
        d.ack(D2, "recap");
        assert!(d.recap(D2, false).is_none(), "shown: once");
        assert!(d.recap(D2, true).is_some(), "a click still works");
        let mut e = Data::default();
        e.add(D2, "A\u{1f}x", 59);
        assert!(e.recap(D2, true).is_none(), "under a minute");
    }

    #[test]
    fn a_broken_file_starts_again() {
        assert!(parse("{not json").1);
        assert!(parse("").1);
        let (d, bad) = parse(r#"{"today":{"date":"2026-12-16","total":9}}"#);
        assert!(!bad, "missing fields use defaults");
        assert_eq!(d.today.total, 9);
        let (d, bad) = parse("{}");
        assert!(!bad && d.days.is_empty());
    }

    #[test]
    fn song_text_is_cleaned() {
        assert_eq!(key_of("", "x"), "");
        assert_eq!(key_of("Unknown", "x"), "");
        assert_eq!(key_of("A\nB\u{7}", "C"), "A B\u{1f}C");
        assert_eq!(key_of("a\u{202e}b", ""), "a b\u{1f}", "bidi override");
        assert_eq!(key_of(&"x".repeat(500), "").chars().filter(|c| *c == 'x').count(), 120);
    }
}
