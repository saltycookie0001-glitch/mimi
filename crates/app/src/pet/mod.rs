//! What Mimi is doing now: turns time, cursor moves and clicks into a pose. From mimi-rust/src/pet.rs.

pub mod bars;
mod draw;
mod dress;
pub mod layered;
pub mod maths;
mod shapes;
pub mod strip;
pub mod tint;
pub mod tone;

use crate::motion::Shape;
pub use draw::{Pose, place};
use maths::{Blink, Follow, HAT_OFF_SECS, LID_FRAME_SECS, LID_STEPS, NOD_SECS, PUT_ON_SECS, SLEEP_SECS, SQUISH_SECS, WAKE_SECS, hat_drop, hat_off, look, quantise, squash, squish};

/// What Mimi wears from the Kiln. hat: 0 none, 1 beret, 2 sprout, 3 teapot. glaze: 0, 1 celadon, 2 honey.
/// mood: 0, 1 wink, 2 starry.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Wear {
    pub hat: u8,
    pub glaze: u8,
    pub blush: bool,
    pub mood: u8,
}

/// The motion of a change of clothes.
#[derive(Clone, Copy)]
enum Dress {
    Drop,
    /// The hat that goes.
    Off(u8),
    Squash,
}

pub struct Pet {
    wear: Wear,
    dress: Option<(f64, Dress)>,
    /// The running focus round: its end (ms since 1970) and its minutes.
    round: Option<(i64, u32)>,
    /// Pixels per logical px: the progress line moves in whole pixels.
    pub scale: f32,
    follow: Follow,
    blink: Blink,
    moved_at: f64,
    /// When the last sleep ended, and how far the lid was shut then.
    woke_at: f64,
    woke_from: f64,
    squish_at: Option<f64>,
    /// Test switch: a simulated cursor circles the face at this speed (rad/s).
    pub follow_loop: Option<f64>,
    pub no_sleep: bool,
    /// Reduced motion: no eased gaze, no squish; the lids snap.
    pub calm: bool,
    /// Tucked to the screen edge: there is no face to see, so nothing moves and nothing wakes it.
    pub tucked: bool,
    /// The revision of the strip's words (pet/strip.rs); 0: none.
    pub strip: u32,
    /// A strip shows: her eyes stay open.
    pub held: bool,
}

impl Pet {
    pub fn new(now: f64, seed: u64) -> Self {
        Self {
            wear: Wear::default(),
            dress: None,
            round: None,
            scale: 1.0,
            follow: Follow::default(),
            blink: Blink::new(now, seed),
            moved_at: now,
            woke_at: f64::NEG_INFINITY,
            woke_from: 0.0,
            squish_at: None,
            follow_loop: None,
            no_sleep: false,
            calm: false,
            tucked: false,
            strip: 0,
            held: false,
        }
    }

    /// The cursor moved to (dx, dy) logical px from the face centre.
    pub fn cursor(&mut self, dx: f64, dy: f64, now: f64) {
        self.keep_awake(now);
        let to = quantise(look(dx, dy));
        if self.calm { self.follow.jump(to) } else { self.follow.aim(to, now) }
    }

    /// A look at (dx, dy) from the face, as `cursor`, but it does not count as the owner being there: a sleeping
    /// Mimi takes no notice (false).
    pub fn glance(&mut self, dx: f64, dy: f64, now: f64) -> bool {
        if self.asleep(now) {
            return false;
        }
        let to = quantise(look(dx, dy));
        if self.calm {
            self.follow.jump(to)
        } else {
            self.follow.aim(to, now)
        }
        true
    }

    /// Mimi does not fall asleep while this is called (an open panel); a sleeping one wakes.
    pub fn keep_awake(&mut self, now: f64) {
        if self.asleep(now) {
            (self.woke_from, self.woke_at) = (self.sleep_lid(now), now);
        }
        self.moved_at = now;
    }

    /// A pet: the face squishes.
    pub fn pat(&mut self, now: f64) {
        self.squish_at = (!self.calm).then_some(now);
    }

    /// What she wears now; `moves`: a change shows its motion.
    pub fn dress(&mut self, wear: Wear, now: f64, moves: bool) {
        let old = std::mem::replace(&mut self.wear, wear);
        if old == wear || !moves || self.calm {
            return;
        }
        let kind = match (old.hat == wear.hat, wear.hat) {
            (true, _) => Dress::Squash,
            (false, 0) => Dress::Off(old.hat),
            (false, _) => Dress::Drop,
        };
        self.dress = Some((now, kind));
    }

    pub fn set_round(&mut self, round: Option<(i64, u32)>) {
        self.round = round;
    }

    /// The running focus round: its end (ms since 1970) and its minutes.
    pub fn round(&self) -> Option<(i64, u32)> {
        self.round
    }

    /// The progress line in pixels of a body `width` wide, and the seconds to its next pixel.
    fn line(&self, width: f32) -> Option<(u16, f64)> {
        let (end, minutes) = self.round?;
        let left = (end - unix_ms()) as f64 / 1000.0;
        let whole = f64::from(minutes.max(1)) * 60.0;
        let pixels = f64::from(width * self.scale);
        let at = (1.0 - left / whole).clamp(0.0, 1.0) * pixels;
        let wait = if left > 0.0 { (at.floor() + 1.0 - at) * whole / pixels } else { 1.0 };
        Some((at as u16, wait))
    }

    fn asleep(&self, now: f64) -> bool {
        !self.no_sleep && !self.held && now - self.moved_at >= SLEEP_SECS
    }

    /// The lid for sleep and waking (0 open, 1 shut).
    fn sleep_lid(&self, now: f64) -> f64 {
        if self.asleep(now) {
            if self.calm { 1.0 } else { ((now - self.moved_at - SLEEP_SECS) / NOD_SECS).min(1.0) }
        } else if self.calm {
            0.0
        } else {
            (self.woke_from - (now - self.woke_at) / WAKE_SECS).max(0.0)
        }
    }

    /// The lid is on its way: a new picture is due soon.
    fn lid_moving(&self, now: f64) -> bool {
        let nodding = self.asleep(now) && now - self.moved_at - SLEEP_SECS < NOD_SECS;
        self.blink.running(now) || !self.calm && (nodding || now - self.woke_at < WAKE_SECS)
    }

    pub fn pose(&mut self, now: f64, shape: Shape) -> Pose {
        if let Some(speed) = self.follow_loop {
            self.cursor(300.0 * (speed * now).cos(), 300.0 * (speed * now).sin(), now);
        }
        if self.squish_at.is_some_and(|at| now - at >= SQUISH_SECS) {
            self.squish_at = None;
        }
        let asleep = self.asleep(now);
        let mut blink = self.blink.tick(now, asleep);
        if self.calm {
            blink = if self.blink.running(now) { 1.0 } else { 0.0 };
        }
        let lid = (blink.max(self.sleep_lid(now)) * f64::from(LID_STEPS)).round() as u8;
        let (x, y) = quantise(self.follow.at(now));
        let (sx, sy) = self.squish_at.map_or((1.0, 1.0), |at| squish(now - at));
        let (mut sx, mut sy) = (sx as f32, sy as f32);
        let mut hat = (self.wear.hat, 0.0, 1.0);
        if let Some((at, kind)) = self.dress {
            let t = now - at;
            match kind {
                Dress::Squash => {
                    let (w, h) = squash(t).unwrap_or((1.0, 1.0));
                    (sx, sy) = (sx * w, sy * h);
                }
                Dress::Drop => {
                    if let Some((dy, alpha)) = hat_drop(t) {
                        hat = (self.wear.hat, dy, alpha);
                    }
                }
                Dress::Off(old) => {
                    if let Some((dy, alpha)) = hat_off(t) {
                        hat = (old, dy, alpha);
                    }
                }
            }
            if t >= if matches!(kind, Dress::Off(_)) { HAT_OFF_SECS } else { PUT_ON_SECS } {
                self.dress = None;
            }
        }
        // Only the closed body has the line (mimi-1.2 #focus-bar).
        let line = if shape.face == 0.0 && !self.tucked { self.line(shape.w).map(|l| l.0) } else { None };
        // Once the line is reached, eyes that cannot be seen do not change the pose.
        let hidden = self.tucked && shape.h <= crate::motion::TUCKED_HOVER.h;
        let (x, y, lid, asleep, hat) = if hidden { (0.0, 0.0, 0, false, (0, 0.0, 1.0)) } else { (x, y, lid, asleep, hat) };
        let strip = if strip::alpha(shape.w, shape.h, shape.face) > 0.0 { self.strip } else { 0 };
        // The small face of a strip wears no hat (mimi-1.2 look.css).
        let hat = if strip == 0 { hat } else { (0, 0.0, 1.0) };
        Pose {
            look: (x as f32, y as f32),
            lid,
            asleep,
            squish: (sx, sy),
            body: (shape.w, shape.h, shape.r),
            face: shape.face,
            wear: self.wear,
            hat,
            line,
            strip,
            perch: Default::default(),
            tint: Default::default(),
        }
    }

    /// True while a frame clock is needed. A lid moves in few steps: a timer is enough for it.
    pub fn animating(&self, now: f64) -> bool {
        !self.tucked && (self.follow_loop.is_some() || self.squish_at.is_some() || self.dress.is_some() || self.follow.moving(now))
    }

    /// The next time at which the pose can change on its own (only used at rest).
    pub fn next_change(&self, now: f64) -> Option<f64> {
        if self.tucked {
            return None;
        }
        if self.lid_moving(now) {
            return Some(now + LID_FRAME_SECS);
        }
        // A picked strip that does not show (over a full screen app) wakes her no more often than none.
        let width = if self.strip != 0 && self.held { strip::W } else { crate::motion::CLOSED.w };
        let line = self.line(width).map(|l| now + l.1);
        // A sleeping Mimi changes only when the mouse moves, or with the progress line.
        if self.asleep(now) {
            return line;
        }
        let sleep = if self.no_sleep || self.held { f64::INFINITY } else { self.moved_at + SLEEP_SECS };
        let next = sleep.min(self.blink.next);
        Some(line.map_or(next, |at| next.min(at)))
    }
}

fn unix_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::CLOSED;

    fn pet() -> Pet {
        let mut p = Pet::new(0.0, 1);
        p.no_sleep = true;
        p
    }

    #[test]
    fn a_new_hat_drops_a_gone_hat_flies_and_calm_is_still() {
        let mut p = pet();
        let hat = Wear { hat: 1, ..Wear::default() };
        p.dress(hat, 0.0, false);
        assert_eq!((p.pose(0.0, CLOSED).hat, p.animating(0.0)), ((1, 0.0, 1.0), false), "at start");
        p.dress(Wear::default(), 1.0, true);
        let off = p.pose(1.1, CLOSED).hat;
        assert!(off.0 == 1 && off.1 < 0.0 && off.2 < 1.0, "{off:?}");
        assert_eq!(p.pose(2.0, CLOSED).hat, (0, 0.0, 1.0));
        assert!(!p.animating(2.0));
        p.dress(hat, 3.0, true);
        assert_eq!(p.pose(3.0, CLOSED).hat, (1, -1.7, 0.0));
        p.dress(Wear { glaze: 1, ..hat }, 4.0, true);
        assert!(p.pose(4.15, CLOSED).squish.0 > 1.0);
        p.calm = true;
        p.pose(9.0, CLOSED);
        p.dress(Wear::default(), 9.0, true);
        assert!(!p.animating(9.0));
    }

    #[test]
    fn a_tucked_pet_asks_for_no_wake_and_keeps_its_picture() {
        let mut p = pet();
        p.no_sleep = false;
        p.set_round(Some((unix_ms() + 750_000, 25)));
        p.tucked = true;
        p.cursor(200.0, 100.0, 1.0);
        p.pat(1.0);
        let pose = p.pose(1.05, crate::motion::TUCKED);
        assert_eq!((pose.look, pose.lid, pose.line, pose.hat.0), ((0.0, 0.0), 0, None, 0));
        assert_eq!(pose.look, p.pose(100.0, crate::motion::TUCKED).look);
        assert!(!p.animating(1.05) && p.next_change(1.05).is_none());
    }

    #[test]
    fn a_strip_that_does_not_show_adds_no_line_wakes() {
        let mut p = pet();
        p.set_round(Some((unix_ms() + 750_000, 25)));
        let without = p.next_change(0.0).unwrap();
        p.strip = 1;
        assert!((p.next_change(0.0).unwrap() - without).abs() < 0.5, "hidden");
        p.held = true;
        assert!(p.next_change(0.0).unwrap() < without - 0.5, "shown: a wider line grows a pixel sooner");
    }

    #[test]
    fn a_strip_keeps_her_eyes_open_and_hides_the_hat() {
        let mut p = pet();
        p.no_sleep = false;
        p.dress(Wear { hat: 1, ..Wear::default() }, 0.0, false);
        (p.held, p.strip) = (true, 7);
        let strip = p.pose(60.0, crate::motion::STRIP);
        assert_eq!((strip.asleep, strip.strip, strip.hat.0), (false, 7, 0));
        // No wake of its own but the blink.
        assert_eq!(p.next_change(60.0), Some(p.blink.next));
        (p.held, p.strip) = (false, 0);
        let closed = p.pose(61.0, CLOSED);
        assert_eq!((closed.asleep, closed.strip, closed.hat.0), (true, 0, 1));
    }

    #[test]
    fn the_line_grows_with_the_round_and_wakes_the_pet_once_a_pixel() {
        let mut p = pet();
        assert_eq!(p.pose(0.0, CLOSED).line, None);
        // Half of a round of 25 minutes is left.
        p.set_round(Some((unix_ms() + 750_000, 25)));
        let line = p.pose(0.0, CLOSED).line.unwrap();
        assert!((34..=35).contains(&line), "{line}");
        let wait = p.line(CLOSED.w).unwrap().1;
        assert!(wait > 0.0 && wait <= 1500.0 / 70.0 + 0.01, "{wait}");
        p.no_sleep = false;
        assert!(p.next_change(100.0).is_some(), "a sleeping pet still moves the line");
    }
}
