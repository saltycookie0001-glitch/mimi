//! Pure maths: eye follow, blink and sleep schedule, squish curve, hit shape, soft shadow.
//! Lengths are logical px (100% scale), times are seconds.

pub const SLEEP_SECS: f64 = 6.0;
pub const SQUISH_SECS: f64 = 0.52;

/// Where the eyes go for a cursor at (dx, dy) from the face centre (main.ts, look()).
pub fn look(dx: f64, dy: f64) -> (f64, f64) {
    let (d, a) = (dx.hypot(dy), dy.atan2(dx));
    let m = (d / 220.0).min(1.0);
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    (tenth(a.cos() * m * 4.0), tenth(a.sin() * m * 3.0))
}

/// The gaze: a critically damped spring to the newest look, so a new target turns the eyes without a jump.
#[derive(Default)]
pub struct Follow {
    from: (f64, f64),
    speed: (f64, f64),
    to: (f64, f64),
    start: f64,
}

/// Spring strength of the gaze (rad/s): the eyes are there after about 0.2 s.
const GAZE: f64 = 25.0;

impl Follow {
    pub fn aim(&mut self, to: (f64, f64), now: f64) {
        if to != self.to {
            (self.from, self.speed) = (self.at(now), self.velocity(now));
            (self.to, self.start) = (to, now);
        }
    }

    /// No easing (reduced motion).
    pub fn jump(&mut self, to: (f64, f64)) {
        *self = Self { from: to, to, speed: (0.0, 0.0), start: f64::NEG_INFINITY };
    }

    /// Distance to the target and speed, on one axis, `t` s after the start.
    fn axis(d: f64, v: f64, t: f64) -> (f64, f64) {
        let b = v + GAZE * d;
        let decay = (-GAZE * t).exp();
        (decay * (d + b * t), decay * (b - GAZE * d - GAZE * b * t))
    }

    fn state(&self, now: f64) -> ((f64, f64), (f64, f64)) {
        if !self.moving(now) {
            return (self.to, (0.0, 0.0));
        }
        let t = now - self.start;
        let x = Self::axis(self.from.0 - self.to.0, self.speed.0, t);
        let y = Self::axis(self.from.1 - self.to.1, self.speed.1, t);
        ((self.to.0 + x.0, self.to.1 + y.0), (x.1, y.1))
    }

    pub fn at(&self, now: f64) -> (f64, f64) {
        self.state(now).0
    }

    fn velocity(&self, now: f64) -> (f64, f64) {
        self.state(now).1
    }

    pub fn moving(&self, now: f64) -> bool {
        // After 0.35 s even a full turn at speed is below the quarter px that shows.
        now - self.start < 0.35 && (self.from != self.to || self.speed != (0.0, 0.0))
    }
}

/// One step of the eyelid (the lid has 8 steps from open to shut).
pub const LID_STEPS: u8 = 8;
/// A blink: the lid shuts, stays shut and opens again.
pub const BLINK: (f64, f64, f64) = (0.06, 0.03, 0.09);
pub const BLINK_SECS: f64 = BLINK.0 + BLINK.1 + BLINK.2;
/// How long the lids take to shut for sleep, and to open on waking.
pub const NOD_SECS: f64 = 0.3;
pub const WAKE_SECS: f64 = 0.12;
/// How often a moving lid needs a new picture.
pub const LID_FRAME_SECS: f64 = 0.02;

/// How far the lid is shut `t` s after the start of a blink (0 open, 1 shut).
pub fn blink_lid(t: f64) -> f64 {
    let (close, hold, open) = BLINK;
    if !(0.0..BLINK_SECS).contains(&t) {
        0.0
    } else if t < close {
        t / close
    } else if t < close + hold {
        1.0
    } else {
        1.0 - (t - close - hold) / open
    }
}

/// A blink every 2.5 to 5.5 s.
pub struct Blink {
    pub next: f64,
    pub started: f64,
    seed: u64,
}

impl Blink {
    pub fn new(now: f64, seed: u64) -> Self {
        let mut b = Self { next: now, started: f64::NEG_INFINITY, seed: seed | 1 };
        b.next = now + b.gap();
        b
    }

    fn gap(&mut self) -> f64 {
        // xorshift64: enough for a blink, no crate needed.
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        2.5 + 3.0 * (self.seed % 10_000) as f64 / 10_000.0
    }

    /// Starts a blink when it is due and gives the lid now. A sleeping Mimi skips it.
    pub fn tick(&mut self, now: f64, asleep: bool) -> f64 {
        if now >= self.next {
            if !asleep && now - self.next < 0.5 {
                self.started = now;
            }
            self.next = now + self.gap();
        }
        if asleep { 0.0 } else { blink_lid(now - self.started) }
    }

    pub fn running(&self, now: f64) -> bool {
        now - self.started < BLINK_SECS
    }
}

/// CSS `ease-out`: cubic-bezier(0, 0, .58, 1).
pub fn ease_out(x: f64) -> f64 {
    let bez = |t: f64, p1: f64, p2: f64| {
        let u = 1.0 - t;
        3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..32 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, 0.0, 0.58) < x { lo = mid } else { hi = mid }
    }
    bez(lo, 0.0, 1.0)
}

/// Body scale `t` seconds after a click (pet.ts). The easing covers the whole animation; the four keyframes are evenly spaced.
pub fn squish(t: f64) -> (f64, f64) {
    const K: [(f64, f64); 4] = [(1.0, 1.0), (1.08, 0.86), (0.96, 1.06), (1.0, 1.0)];
    if !(0.0..SQUISH_SECS).contains(&t) {
        return (1.0, 1.0);
    }
    let p = ease_out(t / SQUISH_SECS) * 3.0;
    let i = (p as usize).min(2);
    let f = p - i as f64;
    (K[i].0 + (K[i + 1].0 - K[i].0) * f, K[i].1 + (K[i + 1].1 - K[i].1) * f)
}

/// CSS cubic-bezier(x1, y1, x2, y2) at `x`.
fn bezier(x: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let bez = |t: f64, p1: f64, p2: f64| {
        let u = 1.0 - t;
        3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..32 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, x1, x2) < x { lo = mid } else { hi = mid }
    }
    bez(lo, y1, y2)
}

/// A CSS keyframe list at progress `p`: (place 0..1, values). The easing runs on each step, as in CSS.
fn keys(p: f64, list: &[(f64, f64, f64)], ease: [f64; 4]) -> (f32, f32) {
    let i = list.iter().rposition(|k| k.0 <= p).unwrap_or(0).min(list.len() - 2);
    let (from, to) = (list[i], list[i + 1]);
    let f = bezier((p - from.0) / (to.0 - from.0), ease[0], ease[1], ease[2], ease[3]);
    ((from.1 + (to.1 - from.1) * f) as f32, (from.2 + (to.2 - from.2) * f) as f32)
}

/// The longest motion of a piece that is put on (the hat drop).
pub const PUT_ON_SECS: f64 = 0.62;
const SQUASH_SECS: f64 = 0.5;
pub const HAT_OFF_SECS: f64 = 0.22;

/// The face as a new piece goes on (look.css .m-dress): width and height, `t` s after.
pub fn squash(t: f64) -> Option<(f32, f32)> {
    (0.0..SQUASH_SECS).contains(&t).then(|| keys(t / SQUASH_SECS, &[(0.0, 1.0, 1.0), (0.3, 1.05, 0.93), (0.6, 0.98, 1.04), (1.0, 1.0, 1.0)], [0.0, 0.0, 0.58, 1.0]))
}

/// A hat that drops on (look.css grow-drop): how far below its place, as a part of its height, and its alpha.
pub fn hat_drop(t: f64) -> Option<(f32, f32)> {
    if !(0.0..PUT_ON_SECS).contains(&t) {
        return None;
    }
    let (p, ease) = (t / PUT_ON_SECS, [0.3, 0.7, 0.4, 1.0]);
    let (dy, _) = keys(p, &[(0.0, -1.7, 0.0), (0.68, 0.14, 0.0), (1.0, 0.0, 0.0)], ease);
    let (alpha, _) = keys(p, &[(0.0, 0.0, 0.0), (0.45, 1.0, 0.0), (1.0, 1.0, 0.0)], ease);
    Some((dy, alpha))
}

/// A hat that goes (look.css grow-off): the same pair.
pub fn hat_off(t: f64) -> Option<(f32, f32)> {
    (0.0..HAT_OFF_SECS).contains(&t).then(|| keys(t / HAT_OFF_SECS, &[(0.0, 0.0, 1.0), (1.0, -0.35, 0.0)], [0.42, 0.0, 1.0, 1.0]))
}

/// The body in row `y` (pixel centre) of a `w` x `h` shape with round bottom corners of radius `r`:
/// first and one-past-last column whose centre is inside.
pub fn row_span(y: i32, w: i32, h: i32, r: i32) -> Option<(i32, i32)> {
    if y < 0 || y >= h {
        return None;
    }
    let r = f64::from(r.min(h).min(w / 2));
    let dy = (f64::from(y) + 0.5 - (f64::from(h) - r)).max(0.0);
    let inset = (r - (r * r - dy * dy).max(0.0).sqrt() - 0.5).ceil().max(0.0) as i32;
    (inset < w - inset).then_some((inset, w - inset))
}

/// A Gaussian blurred shadow (CSS blur radius = 2 sigma) as 1 px rings: (inflation of the ring centre, alpha).
/// Only the ring pixels are filled, so a large panel costs its perimeter, not its area.
pub fn shadow_rings(alpha: f64, blur: f64) -> Vec<(f64, f32)> {
    let sigma = blur / 2.0;
    let reach = blur.ceil() as i32;
    let cover = |d: f64| alpha * 0.5 * (1.0 - erf(d / (sigma * std::f64::consts::SQRT_2)));
    (-reach..reach)
        .map(|k| {
            let d = f64::from(k) + 0.5;
            (d, cover(d) as f32)
        })
        .collect()
}

/// The eye offset in steps of a quarter px: smaller moves are not visible and need no new frame.
pub fn quantise((x, y): (f64, f64)) -> (f64, f64) {
    let step = |v: f64| (v * 4.0).round() / 4.0;
    (step(x), step(y))
}

fn erf(x: f64) -> f64 {
    // Abramowitz and Stegun 7.1.26, error below 1.5e-7.
    let t = 1.0 / (1.0 + 0.3275911 * x.abs());
    let p = t * (0.254829592 + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    (1.0 - p * (-x * x).exp()).copysign(x)
}

#[cfg(test)]
mod tests;
