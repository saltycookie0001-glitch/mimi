//! The content of the panel over time (Slint's Reveal): it comes in once the body has room for it and fades out with
//! the body at close.

use crate::motion::{CLOSED, Shape};

/// All of it is in this long after there is room: the last step is 5, 30 ms apart, each 110 ms.
const SEQUENCE_SECS: f64 = 0.27;
/// The clock of the sequence stops here: a value that still changed would make the window draw again at every turn.
const DONE_MS: f64 = 300.0;
/// The fade when the content comes back after a turn, and at close with reduced motion.
const FADE_SECS: f64 = 0.1;

pub struct Content {
    /// When the body had room; None: not yet.
    from: Option<f64>,
    fade: f64,
    last: f64,
    /// Since the close: the body height then, and the time.
    closing: Option<(f32, f64)>,
    /// The shown panel changes its own height: its content stays.
    resizing: bool,
}

impl Content {
    pub fn new() -> Self {
        Self { from: None, fade: 1.0, last: 0.0, closing: None, resizing: false }
    }

    /// A new page: its content waits for room again.
    pub fn restart(&mut self, now: f64) {
        *self = Self { last: now, ..Self::new() };
    }

    /// The same page grows or shrinks: what is in does not fade out while the body moves.
    pub fn resize(&mut self) {
        self.resizing = self.from.is_some();
    }

    pub fn close(&mut self, now: f64, height: f32) {
        self.closing = Some((height, now));
        self.last = now;
    }

    /// The close is turned round: what was in stays in.
    pub fn reopen(&mut self, now: f64) {
        self.closing = None;
        self.from = Some(now - SEQUENCE_SECS);
        self.last = now;
    }

    /// (ms since there is room, opacity of the whole) for this frame.
    pub fn step(&mut self, now: f64, body: Shape, target: Shape, calm: bool) -> (f32, f32) {
        let dt = now - std::mem::replace(&mut self.last, now);
        match self.closing {
            Some((_, at)) if calm => self.fade = self.fade.min((1.0 - (now - at) / FADE_SECS).max(0.0)),
            Some((height, _)) => {
                // Gone when the body is half way back: before the cut through it gets in the way.
                let left = f64::from((body.h - CLOSED.h) / (height - CLOSED.h).max(1.0));
                self.fade = self.fade.min(((left - 0.55) / 0.4).clamp(0.0, 1.0));
            }
            None => {
                // Never strong over a body that would cut it (a turn in the middle of a close).
                let cover = if self.resizing { 1.0 } else { f64::from((body.w / target.w).min(body.h / target.h)) };
                self.resizing &= (body.h - target.h).abs() > 0.5;
                self.fade = (self.fade + dt / FADE_SECS).min(((cover - 0.75) / 0.2).clamp(0.0, 1.0));
                if self.from.is_none() && body.w >= target.w * 0.96 && body.h >= target.h * 0.9 {
                    self.from = Some(now);
                }
            }
        }
        // 1 ms in, so that the first element is on its way in this frame already.
        let t = self.from.map_or(-1.0, |from| ((now - from) * 1000.0 + 1.0).min(DONE_MS));
        (t as f32, self.fade as f32)
    }

    /// True while the content still comes in.
    pub fn busy(&self, now: f64) -> bool {
        self.closing.is_none() && (self.fade < 1.0 || self.from.is_some_and(|from| now - from < SEQUENCE_SECS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::{Motion, panel};

    #[test]
    fn content_is_in_within_half_a_second_and_goes_before_the_body_is_closed() {
        let home = panel(470.0, 224.0);
        let (mut motion, mut content) = (Motion::rest(CLOSED), Content::new());
        motion.open(home, 0.0);
        content.restart(0.0);
        let room = (0..=550).map(|i| f64::from(i) * 0.001).map(|t| (t, content.step(t, motion.at(t), home, false).0)).find(|f| f.1 >= 0.0).unwrap().0;
        assert!(room < 0.23 && room + SEQUENCE_SECS <= 0.5, "{room}");
        (230..=550).for_each(|i| _ = content.step(f64::from(i) * 0.001, motion.at(f64::from(i) * 0.001), home, false));
        assert!(!content.busy(0.55));
        // At rest nothing changes, or the panel would be drawn again and again.
        assert_eq!(content.step(0.6, motion.at(0.6), home, false), content.step(9.0, motion.at(9.0), home, false));
        motion.aim(CLOSED, 1.0);
        content.close(1.0, home.h);
        assert!(content.step(1.02, motion.at(1.02), CLOSED, false).1 > 0.8, "not gone in one frame");
        assert_eq!(content.step(1.3, motion.at(1.3), CLOSED, false).1, 0.0);
    }
}
