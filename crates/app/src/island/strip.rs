//! The strip's state: what it is about, and the body and the wake that follow (STRIPS.md). It only reads: the alarm
//! list on the core's "alarms" event, the focus round the pet already has, the volume from its listener. It runs
//! after the panels' hooks and inside a catch: a ring never waits for it.

use super::Island;
use crate::backend::Backend;
use crate::log::note;
use crate::motion::{CLOSED, STRIP, Shape};
use crate::panels::alarm::whole_clock;
use crate::pet::strip as art;
use crate::strip::{self, Pick, Retry, Soon, VOLUME_MS, View};
use mimi_core::alarms::{cmd, now_ms};
use serde_json::Value;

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
}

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
        if self.strip.view.is_some() { STRIP } else { CLOSED }
    }

    pub(super) fn strip_event(&mut self, name: &str, value: &Value) {
        match name {
            "alarms" => self.read_alarms(),
            "volume" => {
                if let Some(level) = value.as_f64() {
                    self.strip.volume = Some(((level * 100.0).round().clamp(0.0, 100.0) as u8, now_ms() + VOLUME_MS));
                }
            }
            _ => {}
        }
    }

    pub(super) fn read_alarms(&mut self) {
        art::guarded(|| {
            self.strip.soon = strip::soon(&cmd::alarms_list());
            // The name or the time may have changed with the same countdown.
            self.strip.made = None;
            Ok(())
        });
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
            let picked = if art::broken() { None } else { strip::pick(self.strip.soon.as_ref(), self.pet.round(), self.strip.volume, now_ms()) };
            let made = picked.map(|p| (p.0, lang));
            if made != self.strip.made {
                self.strip.made = made;
                let label = self.strip.soon.as_ref().map_or("", |s| s.label.as_str());
                self.strip.view = picked.map(|p| strip::view(p.0, lang, label, |at| whole_clock(at, self.lang)));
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
