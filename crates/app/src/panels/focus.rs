//! The focus timer (mimi-1.2: focus.ts and the two Settings rows). The core keeps the round (focus.rs) and Today
//! started it: it is the one truth, also for the Kiln and Today. This file never calls `focus::spawn`.

#[path = "focus_rules.rs"]
pub mod rules;

use super::{Ctx, Def, job, kiln, today};
use crate::backend::Backend;
use crate::log::note;
use crate::{FocusData, PanelWindow, notice};
use chrono::Utc;
use mimi_core::events::{self as core_events, Emit};
use mimi_core::focus;
use serde_json::Value;
use slint::{ComponentHandle, Model, SharedString, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::Duration;

pub const DEF: Def = Def { start, wire, fill, event, card, answer, height, ..Def::NONE };

/// The name in panels.list, and the id of the one card.
const NAME: &str = "focus";
const DONE: &str = "done";
/// The chosen length, next to the other settings of this build.
const FILE: &str = "focus-length";

#[derive(Default)]
struct State {
    emit: Option<Emit>,
    file: PathBuf,
    /// The chosen length; 0: none yet, the last round counts.
    chosen: u32,
    /// The core could not write focus.json / this file could not be written.
    round_unsaved: bool,
    length_unsaved: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    /// The height that the last fill gave the panel; 0: not filled yet.
    static TALL: Cell<f32> = const { Cell::new(0.0) };
    static RETRY: Timer = Timer::default();
}

/// What the core says now.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Snap {
    /// The end of the running round, ms since 1970.
    pub end_at: Option<i64>,
    pub len_min: u32,
    pub stars: u32,
    pub streak: u32,
    pub best: u32,
    pub crown: bool,
}

pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

fn snap_of(v: &Value) -> Snap {
    let number = |key: &str| v[key].as_u64().unwrap_or(0) as u32;
    Snap {
        end_at: v["end_at"].as_i64().filter(|end| *end > now_ms()),
        len_min: number("len_min"),
        stars: number("stars_today"),
        streak: number("streak"),
        best: number("best"),
        crown: v["crown"] == true,
    }
}

pub fn snapshot() -> Snap {
    snap_of(&serde_json::to_value(focus::focus_status()).unwrap_or_default())
}

/// The minutes of the next round.
pub fn length(last: u32) -> u32 {
    rules::length_or(STATE.with_borrow(|s| if s.chosen > 0 { s.chosen } else { last }))
}

/// Tells the other panels: the commands of the core send nothing by themselves.
fn tell(name: &str, value: Value) {
    if let Some(emit) = STATE.with_borrow(|s| s.emit.clone()) {
        core_events::send(&emit, name, &value);
    }
}

/// false: the core refused.
pub fn start_round() -> bool {
    let minutes = length(snapshot().len_min);
    match focus::focus_start(minutes) {
        Ok(status) => {
            tell("focus-state", serde_json::to_value(status).unwrap_or_default());
            true
        }
        Err(e) => {
            note!("focus not started: {e}");
            false
        }
    }
}

/// A stopped round has no star: "focus-lapsed" also makes Today drop the task that it was for.
pub fn stop_round() {
    tell("focus-lapsed", serde_json::to_value(focus::focus_stop()).unwrap_or_default());
}

/// The end (ms since 1970) and the minutes of the running round.
pub fn round() -> Option<(i64, u32)> {
    let snap = snapshot();
    snap.end_at.map(|end| (end, snap.len_min))
}

/// "Reset streak".
pub fn reset() {
    tell("focus-state", serde_json::to_value(focus::focus_reset()).unwrap_or_default());
}

/// For Today's start: a round that ended while Mimi was closed gets its break card (only the first reader of the
/// core's status hears of it, and that is Today).
pub fn ended_while_closed() {
    notice::post(NAME, DONE);
}

fn start(backend: &Backend) {
    let file = backend.dir.join(FILE);
    let chosen = std::fs::read_to_string(&file).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    STATE.with_borrow_mut(|s| (s.emit, s.file, s.chosen) = (Some(backend.emit.clone()), file, chosen));
}

pub fn choose(minutes: u32) {
    STATE.with_borrow_mut(|s| s.chosen = rules::length_or(minutes));
    save_length();
}

/// The chosen length is not on disk yet.
pub fn length_unsaved() -> bool {
    STATE.with_borrow(|s| s.length_unsaved)
}

/// Writes the chosen length; after a failure again in a few seconds, until a write works.
fn save_length() {
    let failed = STATE.with_borrow_mut(|s| {
        let result = std::fs::write(&s.file, s.chosen.to_string());
        if let Err(e) = &result {
            note!("focus length not saved: {e}");
        }
        s.length_unsaved = result.is_err();
        s.length_unsaved
    });
    if failed {
        // One timer: a new start replaces the one that waits.
        RETRY.with(|t| {
            t.start(TimerMode::SingleShot, Duration::from_secs(3), || {
                save_length();
                job(|_| {});
            });
        });
    }
}

fn event(name: &str, value: &Value) {
    match name {
        "focus-done" => job(|_| {
            // The Kiln says "Time for a break" itself when a new piece plays there. Today's question must not get
            // lost with the card: Today's own job ran before this one.
            if !kiln::celebrating() || today::asking() {
                notice::post(NAME, DONE);
            }
        }),
        "focus-save" => {
            let failed = value["ok"] == false;
            STATE.with_borrow_mut(|s| s.round_unsaved = failed);
            job(|_| {});
        }
        "focus-state" | "focus-lapsed" => job(|_| {}),
        _ => {}
    }
}

fn wire(ui: &PanelWindow) {
    let data = ui.global::<FocusData>();
    data.on_pick(|minutes| job(move |_| choose(minutes.max(0) as u32)));
    data.on_start(|| {
        job(|_| {
            start_round();
        });
    });
    data.on_stop(|| job(|_| stop_round()));
    data.on_reset(|| job(|_| reset()));
    data.on_tick(|| job(|_| {}));
}

/// The four forms of a word, from its place in `FocusData.words`.
fn forms(words: &[String], from: usize) -> &[String] {
    words.get(from..from + 4).unwrap_or_default()
}

/// The places in `FocusData.words`.
const BREAK: usize = 0;
const BEST_SUFFIX: usize = 1;
const NONE_BEST: usize = 2;
const NONE: usize = 3;
const START: usize = 4;
const STREAK: usize = 5;
const STARS: usize = 9;
const DONE_KEY: usize = 13;
const NOT_YET_KEY: usize = 14;

fn words_of(data: &FocusData) -> Vec<String> {
    data.get_words().iter().map(|w: SharedString| w.into()).collect()
}

fn height() -> Option<f32> {
    Some(TALL.get()).filter(|tall| *tall > 0.0)
}

fn fill(ui: &PanelWindow, ctx: &Ctx) {
    let data = ui.global::<FocusData>();
    let words = words_of(&data);
    if words.len() <= NOT_YET_KEY {
        return;
    }
    let (snap, lang) = (snapshot(), Backend::words(ctx.lang));
    let now = now_ms();
    let chosen = length(snap.len_min);
    data.set_running(snap.end_at.is_some());
    data.set_length(chosen as i32);
    data.set_led(snap.end_at.map_or_else(|| rules::clock(i64::from(chosen) * 60_000), |end| rules::clock(end - now)).into());
    data.set_progress(snap.end_at.map_or(0.0, |end| rules::progress(end, snap.len_min, now)));
    data.set_start_text(words[START].replace("{n}", &chosen.to_string()).into());
    data.set_stars(snap.stars as i32);
    data.set_stars_text(rules::plural(forms(&words, STARS), lang, snap.stars).into());
    data.set_streak_text(streak_of(&words, lang, &snap).into());
    data.set_has_history(snap.streak > 0 || snap.best > 0);
    data.set_crown(snap.crown);
    data.set_unsaved(STATE.with_borrow(|s| s.round_unsaved || s.length_unsaved));
    TALL.set(data.get_tall());
}

fn streak_of(words: &[String], lang: i32, snap: &Snap) -> String {
    let streak = rules::StreakWords { days: forms(words, STREAK), best_suffix: &words[BEST_SUFFIX], none_best: &words[NONE_BEST], none: &words[NONE] };
    rules::streak_line(&streak, lang, snap.streak, snap.best)
}

/// Done / Not yet of the task that the round was for. No answer (closed, time out): Today keeps asking.
fn answer(_id: &str, key: Option<usize>) {
    if let Some(key) = key {
        today::answer_ask(key == 0);
    }
}

fn card(ui: &PanelWindow, ctx: &Ctx, _id: &str) -> Option<notice::Card> {
    let words = words_of(&ui.global::<FocusData>());
    let stars = rules::plural(forms(&words, STARS), Backend::words(ctx.lang), snapshot().stars);
    let title = words.get(BREAK)?;
    let keys: Vec<String> = if today::asking() { [DONE_KEY, NOT_YET_KEY].iter().filter_map(|i| words.get(*i).cloned()).collect() } else { Vec::new() };
    let secs = if keys.is_empty() { 9 } else { 14 };
    Some(notice::Card { text: format!("{title} {stars}"), keys, secs: Some(secs) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_of_the_core_is_read_and_a_past_end_is_no_round() {
        let v = serde_json::json!({ "end_at": 1, "len_min": 45, "stars_today": 2, "streak": 7, "best": 9, "crown": true, "unseen": false });
        assert_eq!(snap_of(&v), Snap { end_at: None, len_min: 45, stars: 2, streak: 7, best: 9, crown: true });
        assert!(snap_of(&serde_json::json!({ "end_at": now_ms() + 60_000 })).end_at.is_some());
    }

    #[test]
    fn the_chosen_length_wins_over_the_last_round() {
        assert_eq!((length(45), length(0)), (45, 25));
        STATE.with_borrow_mut(|s| s.chosen = 15);
        assert_eq!(length(45), 15);
    }
}
