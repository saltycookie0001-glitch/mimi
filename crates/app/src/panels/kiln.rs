//! The Kiln (mimi-1.2: kiln.ts and kiln-view.ts): the clay pieces that finished focus sessions fire. The core keeps the
//! count and the worn pieces (grow.rs); this file keeps only what the screen needs.

#[path = "kiln_art.rs"]
mod art;
#[path = "kiln_rules.rs"]
pub(super) mod rules;
#[path = "kiln_view.rs"]
mod view;

use super::{Ctx, Def, focus, job};
use crate::log::note;
use crate::pet::{Wear, maths};
use crate::{KilnData, PanelWindow, Reveal, notice};
use mimi_core::{alarms, grow};
use rules::{Grow, Piece, Reward};
use serde_json::Value;
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub const DEF: Def = Def { wire, fill, event, back, closed, ..Def::NONE };

/// A scene that starts while the panel still grows would be half missed (kiln.ts).
const OPENING: Duration = Duration::from_millis(550);

/// The views.
pub(super) const KILN: i32 = 0;
pub(super) const PIECES: i32 = 1;
pub(super) const MIRROR: i32 = 2;

pub(super) struct State {
    pub table: Vec<Piece>,
    pub grow: Grow,
    /// The panel shows.
    pub on: bool,
    pub view: i32,
    /// The picked cell of Pieces; -1: the one-time welcome line.
    pub sel: i32,
    /// A locked tile of the mirror that was tapped.
    pub pick: Option<usize>,
    pub reward: Reward,
    /// The pieces that are "New" in Pieces for this visit.
    pub fresh: Vec<String>,
    /// The start of the scene or of the glow that runs.
    pub since: Option<Instant>,
    pub glowing: bool,
    pub calm: bool,
    /// The core could not write grow.json.
    pub unsaved: bool,
    /// The count at the last visit: more since then makes the fire swell once.
    // ponytail: not kept across a restart, so the first visit after one has no swell.
    last_sessions: Option<u32>,
    /// When a reward started on its own: the break card would say it twice.
    celebrated: Option<Instant>,
    pub theme: usize,
    pub lang: i32,
    /// A piece was just put on in the mirror: the hat drops, or she squashes a little.
    pub put_on: Option<(Instant, bool)>,
}

impl State {
    fn new() -> Self {
        Self {
            table: rules::table(),
            grow: Grow::default(),
            on: false,
            view: KILN,
            sel: 0,
            pick: None,
            reward: Reward::default(),
            fresh: Vec::new(),
            since: None,
            glowing: false,
            calm: false,
            unsaved: false,
            last_sessions: None,
            celebrated: None,
            theme: 0,
            lang: 0,
            put_on: None,
        }
    }

    /// 0 to 1 along the scene or the glow that runs.
    pub fn t(&self) -> f32 {
        let length = if self.reward.going { rules::SCENE_MS } else { rules::GLOW_MS };
        self.since.map_or(1.0, |at| (Instant::now().saturating_duration_since(at).as_secs_f32() * 1000.0 / length).min(1.0))
    }

    /// Takes what the core says.
    fn take(&mut self, status: serde_json::Result<Value>) {
        if let Some(g) = status.ok().as_ref().and_then(Grow::read) {
            self.grow = g;
        }
    }

    /// Plays the scene of the newest unseen piece, if there is one. Returns what is seen at once (reduced motion).
    fn reward_now(&mut self, wait: Duration) -> Vec<String> {
        let ids: Vec<String> = rules::unseen(&self.table, &self.grow).iter().map(|p| p.id.clone()).collect();
        if ids.is_empty() {
            return Vec::new();
        }
        self.view = KILN;
        self.glowing = false;
        self.fresh.extend(ids.iter().cloned());
        self.since = Some(Instant::now() + wait);
        self.reward.start(ids, self.calm)
    }

    /// The panel opens (kiln.ts enter and shown).
    fn enter(&mut self) -> Vec<String> {
        self.on = true;
        self.view = KILN;
        self.pick = None;
        self.reward = Reward::default();
        self.fresh.clear();
        self.since = None;
        self.glowing = false;
        self.put_on = None;
        self.sel = (rules::earned(&self.table, self.grow.sessions) as i32 - 1).max(0);
        let seen = self.reward_now(OPENING);
        if self.reward.piece.is_none() {
            if self.grow.welcome {
                // The one-time "you already earned" line.
                (self.view, self.sel) = (PIECES, -1);
                self.take(serde_json::to_value(grow::grow_welcome_done()));
            } else if !self.calm && self.last_sessions.is_some_and(|n| self.grow.sessions > n) {
                (self.since, self.glowing) = (Some(Instant::now() + OPENING), true);
            }
        }
        self.last_sessions = Some(self.grow.sessions);
        seen
    }

    fn act(&mut self, name: &str, i: i32) -> Vec<String> {
        let index = usize::try_from(i).ok().filter(|i| *i < self.table.len());
        match (name, index) {
            ("start", _) => {
                focus::start_round();
            }
            ("stop", _) => focus::stop_round(),
            ("skip", _) => {
                self.since = None;
                return self.reward.end();
            }
            ("again", _) => {
                self.since = Some(Instant::now());
                self.reward.again(self.calm);
            }
            ("shelf", Some(i)) => {
                (self.view, self.sel) = (PIECES, i as i32);
                return self.reward.leave();
            }
            ("sel", Some(i)) => self.sel = i as i32,
            ("pieces", _) => {
                self.view = PIECES;
                self.sel = self.sel.max(0);
            }
            ("tryon", Some(i)) => {
                let seen = self.reward.leave();
                if self.table[i].at <= self.grow.sessions && !self.grow.wears(&self.table[i]) {
                    self.wear(i);
                }
                (self.view, self.pick) = (MIRROR, None);
                return seen;
            }
            // A locked tile says when it fires, nothing else.
            ("wear", Some(i)) if self.table[i].at > self.grow.sessions => self.pick = Some(i),
            ("wear", Some(i)) => {
                self.pick = None;
                self.wear(i);
            }
            _ => {}
        }
        Vec::new()
    }

    /// Puts a piece on, or takes it off.
    fn wear(&mut self, i: usize) {
        match grow::grow_wear(self.table[i].id.clone()) {
            Ok(status) => self.take(serde_json::to_value(status)),
            Err(e) => note!("piece not worn: {e}"),
        }
        if !self.calm && self.grow.wears(&self.table[i]) {
            self.put_on = Some((Instant::now(), self.table[i].kind == "hat"));
        }
    }

    /// The panel goes away. Returns the pieces that count as seen: not those of a covered scene, nor of one that had
    /// not begun (mimi-1.2 kiln.ts does not mark a held scene).
    fn leave_panel(&mut self, covered: bool) -> Vec<String> {
        let held = self.since.is_some_and(|at| at > Instant::now());
        self.on = false;
        self.since = None;
        self.glowing = false;
        // Not seen: it plays at the next visit.
        if covered || held { Vec::new() } else { self.reward.leave() }
    }

    /// Back or Esc: from the mirror to Pieces, from Pieces to the kiln.
    fn step_back(&mut self) -> bool {
        match self.view {
            MIRROR => (self.view, self.pick) = (PIECES, None),
            PIECES => self.view = KILN,
            _ => return false,
        }
        self.sel = self.sel.max(0);
        true
    }
}

thread_local! {
    pub(super) static STATE: RefCell<State> = RefCell::new(State::new());
    /// Runs only while a scene or a glow moves.
    static FRAMES: Timer = Timer::default();
    static FORGET: Timer = Timer::default();
}

fn with<R>(work: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(work)
}

/// The core keeps what was seen, so that a scene does not play twice.
fn mark_seen(ids: Vec<String>) {
    if !ids.is_empty() {
        let status = grow::grow_seen(ids);
        with(|s| s.take(serde_json::to_value(status)));
    }
}

pub use art::{hat_pixels, plate_overlay};

/// What she wears, for the real pet.
pub fn worn() -> Wear {
    let g = current();
    let glaze = |id: &str| g.glaze.as_deref() == Some(id);
    Wear {
        hat: match g.hat.as_deref() {
            Some("beret") => 1,
            Some("sprout") => 2,
            Some("teapot") => 3,
            _ => 0,
        },
        glaze: u8::from(glaze("celadon")) + 2 * u8::from(glaze("honey")),
        blush: g.tint.as_deref() == Some("blush"),
        mood: u8::from(g.mood.as_deref() == Some("wink")) + 2 * u8::from(g.mood.as_deref() == Some("starry")),
    }
}

/// The core's own state: this panel's copy is blank until its first visit.
fn current() -> Grow {
    serde_json::to_value(grow::grow_status()).ok().and_then(|v| Grow::read(&v)).unwrap_or_default()
}

/// A piece was earned and its scene was not seen: Mimi opens on the Kiln instead of Home (mimi-1.2 rewardDue).
pub fn reward_due() -> bool {
    !rules::unseen(&rules::table(), &current()).is_empty()
}

/// The line of the Kiln tile on Home: the time left of a running round, else "2 of 8". True: a round runs.
pub fn home_sub(ui: &PanelWindow) -> (String, bool) {
    match focus::snapshot().end_at {
        Some(end) => (focus::rules::clock(end - focus::now_ms()), true),
        None => (view::count_line(ui, rules::earned(&rules::table(), current().sessions), rules::table().len()), false),
    }
}

/// The Kiln has just said "Time for a break" itself.
pub fn celebrating() -> bool {
    with(|s| s.on && s.celebrated.is_some_and(|at| at.elapsed() < Duration::from_secs(5)))
}

fn event(name: &str, value: &Value) {
    match name {
        "grow-update" => {
            let Some(g) = Grow::read(value) else { return };
            job(move |_| {
                let seen = with(|s| {
                    let more = g.sessions > s.grow.sessions;
                    s.grow = g;
                    if !s.on {
                        return Vec::new();
                    }
                    s.last_sessions = Some(s.grow.sessions);
                    if s.reward.going || rules::unseen(&s.table, &s.grow).is_empty() {
                        if more && !s.reward.going && !s.calm {
                            (s.since, s.glowing) = (Some(Instant::now()), true);
                        }
                        return Vec::new();
                    }
                    s.celebrated = Some(Instant::now());
                    s.reward_now(Duration::ZERO)
                });
                mark_seen(seen);
            });
        }
        "grow-save" => {
            let failed = value["ok"] == false;
            job(move |_| with(|s| s.unsaved = failed));
        }
        _ => {}
    }
}

/// A card or a ring lies over the panel: the scene waits and nothing counts as seen.
fn covered() -> bool {
    notice::waiting() || alarms::RINGING.load(Ordering::SeqCst)
}

/// Starts the frame clock when something moves; it stops by itself.
fn animate(ui: &PanelWindow) {
    if !with(|s| s.reward.going || s.glowing || s.put_on.is_some()) || FRAMES.with(Timer::running) {
        return;
    }
    let weak = ui.as_weak();
    FRAMES.with(|t| {
        t.start(TimerMode::Repeated, Duration::from_millis(16), move || {
            let Some(ui) = weak.upgrade() else { return FRAMES.with(Timer::stop) };
            if covered() {
                // It plays again from its start when the panel is in sight.
                return with(|s| s.since = s.since.map(|_| Instant::now()));
            }
            let (seen, done) = with(|s| {
                s.put_on = s.put_on.filter(|(at, _)| at.elapsed().as_secs_f64() < maths::PUT_ON_SECS);
                let mut seen = Vec::new();
                if (s.reward.going || s.glowing) && s.t() >= 1.0 {
                    s.since = None;
                    s.glowing = false;
                    seen = s.reward.end();
                }
                (seen, !s.reward.going && !s.glowing && s.put_on.is_none())
            });
            mark_seen(seen);
            if done {
                FRAMES.with(Timer::stop);
                // The keys change with the end of the scene.
                job(|_| {});
            } else {
                STATE.with_borrow(|s| view::frame(&ui, s));
            }
        });
    });
}

fn wire(ui: &PanelWindow) {
    FRAMES.with(Timer::stop);
    view::wire(ui);
    let data = ui.global::<KilnData>();
    data.on_act(|name, i| job(move |_| mark_seen(with(|s| s.act(&name, i)))));
    data.on_tick(|| job(|_| {}));
}

fn fill(ui: &PanelWindow, ctx: &Ctx) {
    let calm = ui.global::<Reveal>().get_calm();
    let seen = with(|s| {
        (s.calm, s.theme, s.lang) = (calm, ctx.theme, ctx.lang);
        if s.on {
            return Vec::new();
        }
        s.take(serde_json::to_value(grow::grow_status()));
        s.enter()
    });
    mark_seen(seen);
    STATE.with_borrow(|s| view::all(ui, s));
    animate(ui);
}

fn back() -> bool {
    with(State::step_back)
}

/// The pictures of the Kiln take a few MB: they go soon after the panel, unless it comes back.
fn forget_soon() {
    FORGET.with(|t| {
        t.start(TimerMode::SingleShot, Duration::from_millis(700), || {
            if !with(|s| s.on) {
                art::forget();
            }
        });
    });
}

fn closed() {
    FRAMES.with(Timer::stop);
    forget_soon();
    let seen = with(|s| s.leave_panel(covered()));
    mark_seen(seen);
}

#[cfg(test)]
#[path = "kiln_tests.rs"]
mod tests;
