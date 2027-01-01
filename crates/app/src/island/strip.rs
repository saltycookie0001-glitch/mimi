//! The strip's state: what it is about, and the body and the wake that follow (STRIPS.md). It only reads: the alarm
//! list on the core's "alarms" event, the focus round the pet already has, the volume from its listener. It runs
//! after the panels' hooks and inside a catch: a ring never waits for it.

use super::{Island, alarm_on};
use crate::backend::Backend;
use crate::log::note;
use crate::motion::{CLOSED, MUSIC, STRIP, Shape};
use crate::panels::alarm::whole_clock;
use crate::pet::bars::{self, Bars};
use crate::pet::strip as art;
use crate::strip::{self, COVER_PX, Pick, Retry, Soon, VOLUME_MS, View};
use mimi_core::alarms::{cmd, now_ms};
use mimi_core::audio::{self, AudioCmd};
use mimi_core::media::cover;
use serde_json::Value;
use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

#[derive(Default)]
pub(super) struct Strips {
    soon: Option<Soon>,
    /// (percent, shows until, Unix ms)
    volume: Option<(u8, i64)>,
    /// What the words were made for, and in which language.
    made: Option<(Pick, usize)>,
    view: Option<View>,
    /// When the words change next, in island time.
    due: Option<f64>,
    retry: Retry,
    /// The time of the last wheel step, island time.
    wheel: Option<f64>,
    /// A test run's volume: the owner's is never turned.
    made_up: Option<f32>,
    /// The title while a song plays.
    song: Option<String>,
    /// A new number for each change of the title or the cover.
    song_number: u32,
    /// The address of the cover, decoded once, and its pixels when they are ready.
    art: String,
    cover: Option<Arc<[u8]>>,
    /// The level bars and their clock: it runs only while they move.
    bars: Bars,
    bar_clock: slint::Timer,
}

thread_local! {
    /// A decoded cover on its way to the island: (address, pixels).
    static ISLAND_COVER: Cell<Option<(String, Option<Cover>)>> = const { Cell::new(None) };
}

/// The pixels of a cover and its leading colour.
type Cover = (Arc<[u8]>, Option<u32>);

/// A data: address as premultiplied BGRA, `COVER_PX` square with round corners.
fn cover_pixels(address: &str) -> Option<Cover> {
    // 6 px of the 22 px square.
    let mut pixels = cover::square(&cover::data_url_bytes(address)?, COVER_PX, COVER_PX * 6 / 22)?;
    let colour = crate::pet::tone::leading(&pixels);
    for p in pixels.as_chunks_mut::<4>().0 {
        let a = u16::from(p[3]);
        let part = |c: u8| (u16::from(c) * a / 255) as u8;
        (p[0], p[1], p[2]) = (part(p[2]), part(p[1]), part(p[0]));
    }
    Some((pixels.into(), colour))
}

/// 20 frames a second.
const BAR_STEP: Duration = Duration::from_millis(50);

/// mimi-1.2 music.ts: a step of 4 %, at most one each 60 ms (a touchpad sends many small turns).
const WHEEL_STEP: f32 = 0.04;
const WHEEL_GAP: f64 = 0.06;

impl Strips {
    pub fn alarm_shown(&self) -> bool {
        matches!(self.view, Some(View::Alarm { .. }))
    }

    /// When the loop must wake for the strip.
    pub fn due(&self) -> Option<f64> {
        self.due
    }
}

impl Island {
    /// The body of closed Mimi: the strip, or the face alone.
    pub(super) fn closed_shape(&self) -> Shape {
        match self.strip.view {
            Some(View::Music { .. }) => MUSIC,
            Some(_) => STRIP,
            None => CLOSED,
        }
    }

    pub(super) fn strip_event(&mut self, name: &str, value: &Value) {
        match name {
            "alarms" => self.read_alarms(),
            // Not while the Volume panel shows the level itself: the strip would be there after it closes.
            "volume" if self.page != crate::panels::index("volume") => {
                if let Some(level) = value.as_f64() {
                    self.strip.volume = Some(((level * 100.0).round().clamp(0.0, 100.0) as u8, now_ms() + VOLUME_MS));
                }
            }
            // After the music panel has taken the event: its state is the one source (also of a test's made-up song).
            "media" => self.read_music(),
            "wallpaper" => self.wall_answer(),
            "wallpaper-check" => self.wall_check(),
            "strip-cover" => {
                // A cover of an earlier song is dropped.
                if let Some((_, found)) = ISLAND_COVER.take().filter(|c| c.0 == self.strip.art) {
                    let (pixels, colour) = found.unzip();
                    self.tones.song = colour.flatten();
                    self.strip.cover = pixels;
                    self.strip.song_number = self.strip.song_number.wrapping_add(1);
                }
            }
            _ => {}
        }
    }

    /// The title and the cover of the song that plays. The cover is decoded once, on its own thread.
    pub(super) fn read_music(&mut self) {
        art::guarded(|| {
            let media = crate::panels::spotify::media_now();
            let (title, playing, address) = media.unwrap_or_default();
            let song = strip::song(&title, playing);
            let mut changed = song != self.strip.song;
            self.strip.song = song;
            // A change of the song during a pause leaves the old cover's colour out.
            self.tones.live = !title.trim().is_empty() && (playing || address == self.strip.art);
            // A pause keeps the decoded cover for the resume.
            if self.strip.song.is_some() && address != self.strip.art {
                (self.strip.art, self.strip.cover, changed) = (address.clone(), None, true);
                // The last colour stays until the new cover is read: no flash of the wallpaper between two songs.
                if address.is_empty() {
                    self.tones.song = None;
                } else {
                    std::thread::spawn(move || {
                        let found = cover_pixels(&address);
                        let _ = slint::invoke_from_event_loop(move || {
                            ISLAND_COVER.set(Some((address, found)));
                            crate::events::push(crate::events::Ev::Core("strip-cover".into(), Value::Null));
                        });
                    });
                }
            }
            if changed {
                self.strip.song_number = self.strip.song_number.wrapping_add(1);
            }
            Ok(())
        });
    }

    /// The wheel over closed Mimi turns the Windows volume. The listener leaves out Mimi's own changes, so the new
    /// level is sent from here.
    pub(super) fn wheel(&mut self, up: bool) {
        let now = self.now();
        if self.strip.wheel.is_some_and(|at| now - at < WHEEL_GAP) {
            return;
        }
        self.strip.wheel = Some(now);
        let step = if up { WHEEL_STEP } else { -WHEEL_STEP };
        if crate::host::fake() {
            let level = (self.strip.made_up.unwrap_or(0.5) + step).clamp(0.0, 1.0);
            self.strip.made_up = Some(level);
            note!("volume wheel fake {step}");
            self.strip_event("volume", &level.into());
            return;
        }
        mimi_core::async_runtime::spawn(async move {
            // -1: no speaker.
            if let Ok(level) = mimi_core::audio::volume_step(step).await
                && level >= 0.0
            {
                let _ = slint::invoke_from_event_loop(move || crate::events::push(crate::events::Ev::Core("volume".into(), level.into())));
            }
        });
    }

    pub(super) fn read_alarms(&mut self) {
        art::guarded(|| {
            self.strip.soon = strip::soon(&cmd::alarms_list());
            // The name or the time may have changed with the same countdown.
            self.strip.made = None;
            Ok(())
        });
    }

    /// Starts or stops the bars' clock and the speaker meter with it.
    fn bars_turn(&mut self, run: bool) {
        if run == self.strip.bar_clock.running() {
            return;
        }
        audio::meter(run);
        if run {
            // The volume thread may be in its long sleep: a question that changes nothing wakes it.
            audio::send(AudioCmd::Get(std::sync::mpsc::channel().0));
            self.strip.bar_clock.start(slint::TimerMode::Repeated, BAR_STEP, || crate::events::push(crate::events::Ev::Level));
        } else {
            self.strip.bar_clock.stop();
            self.strip.bars = Bars::default();
            self.show_bars(bars::STILL);
        }
        note!("bars run={run}");
    }

    pub(super) fn bars_step(&mut self) {
        if !self.strip.bar_clock.running() {
            return;
        }
        let heights = self.strip.bars.step(bars::heard());
        self.show_bars(heights);
    }

    fn show_bars(&mut self, heights: bars::Heights) {
        if let Err(e) = self.surface.bars(heights) {
            // The next frame draws it all, and builds a lost surface again.
            crate::log::keep!("bars lost: {:?}", e.code());
            self.drawn = None;
        }
    }

    /// After each turn: the words, then the body and the wake that they ask for.
    pub(super) fn strip_turn(&mut self) {
        let now = self.now();
        let shows = self.page.is_none() && !self.tuck.on && !self.host.covered;
        if self.strip.retry.now(art::broken(), now) {
            art::mend();
            note!("strips are tried again");
            self.read_alarms();
            self.strip.made = None;
        }
        let mut revision = 0;
        self.strip.due = None;
        art::guarded(|| {
            let lang = Backend::words(self.lang) as usize;
            let picked =
                if art::broken() { None } else { strip::pick(self.strip.soon.as_ref(), self.pet.round(), self.strip.volume, self.strip.song.as_ref().map(|_| self.strip.song_number), now_ms()) };
            let made = picked.map(|p| (p.0, lang));
            if made != self.strip.made {
                self.strip.made = made;
                let label = match picked {
                    Some((Pick::Music { .. }, _)) => self.strip.song.as_deref(),
                    _ => self.strip.soon.as_ref().map(|s| s.label.as_str()),
                };
                self.strip.view = picked.map(|p| strip::view(p.0, lang, label.unwrap_or(""), |at| whole_clock(at, self.lang)));
                if let Some(View::Music { cover, .. }) = &mut self.strip.view {
                    cover.clone_from(&self.strip.cover);
                }
                note!("strip {:?}", picked.map(|p| p.0));
            }
            revision = art::set(&self.strip.view, lang);
            // A hidden strip wakes nothing: it is read again when it shows.
            self.strip.due = picked.and_then(|p| p.1).filter(|_| shows).map(|ms| now + (ms + 2) as f64 / 1000.0);
            Ok(())
        });
        if art::broken() {
            (self.strip.view, self.strip.made, revision) = (None, None, 0);
        }
        if let Some(at) = self.strip.retry.due(art::broken(), now) {
            self.strip.due = Some(at);
        }
        let music = matches!(self.strip.view, Some(View::Music { .. }));
        self.bars_turn(bars::wanted(music, self.page.is_some(), self.tuck.on, self.host.covered, alarm_on(), self.calm));
        // She looks up when a strip comes, and does not sleep while it shows.
        let held = shows && self.strip.view.is_some();
        if held != self.pet.held {
            self.pet.keep_awake(now);
            self.pet.held = held;
        }
        self.pet.strip = revision;
        // Also after a panel closed and after a fault. With a panel open the close aims by itself.
        // Over a full screen app the hidden body keeps its size: the uncover turns and brings it up to date.
        if self.page.is_none() && !self.host.covered && self.motion.target() != self.rest_shape() {
            self.aim(self.rest_shape(), now);
            self.show_rest_hit();
        }
    }
}
