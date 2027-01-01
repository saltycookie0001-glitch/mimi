//! The size of the island over time: a damped spring per value. A new target keeps the place and the speed of the old
//! move, so a click during a move turns it round without a jump. A value that grows overshoots a little; one that
//! shrinks is quick and calm (no overshoot). Before the closed pet opens, it squashes a little. Logical px, seconds.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shape {
    pub w: f32,
    pub h: f32,
    /// Radius of the bottom corners.
    pub r: f32,
    /// 0 = the closed face (52 x 25), 1 = the panel face (84 x 40).
    pub face: f32,
}

/// Board C of the approved design.
pub const CLOSED: Shape = Shape { w: 70.0, h: 32.0, r: 16.0, face: 0.0 };

/// The closed body as a strip: words, the face and a time (strip.css). STRIPS.md.
pub const STRIP: Shape = Shape { w: crate::pet::strip::W, h: 44.0, r: 22.0, face: 0.0 };

/// Closed while music plays: the face, the cover, the title and the bars (board C).
pub const MUSIC: Shape = Shape { w: crate::pet::strip::MUSIC_W, h: CLOSED.h, r: CLOSED.r, face: 0.0 };

/// The body of an open panel of this size (panels.list).
pub const fn panel(w: f32, h: f32) -> Shape {
    Shape { w, h, r: 32.0, face: 1.0 }
}

/// Tucked away to the screen edge: a thin line (consts.ts SIZE.tucked), a little bigger under the cursor.
pub const TUCKED: Shape = Shape { w: 72.0, h: 7.0, r: 4.0, face: 0.0 };
pub const TUCKED_HOVER: Shape = Shape { w: 96.0, h: 10.0, r: 4.0, face: 0.0 };

/// The window of the closed pet: room for its shadow.
pub const CLOSED_CANVAS: (f32, f32) = (160.0, 56.0);

/// The window that holds a shape at rest, with room for the shadow.
pub fn canvas(s: Shape) -> (f32, f32) {
    // The tucked line lives in the window of the closed pet, though it is wider than her.
    if s.w <= CLOSED_CANVAS.0 - 50.0 && s.h <= CLOSED.h { CLOSED_CANVAS } else { (s.w + 50.0, (s.h * 1.09 + 12.0).ceil()) }
}

/// Spring strength (rad/s) and damping ratio.
const GROW: (f64, f64) = (20.0, 0.74);
const SHRINK: (f64, f64) = (20.0, 1.0);
/// The squash before the pet opens: how long, and by how much (width, height).
const SQUASH_SECS: f64 = 0.06;
const SQUASH: (f32, f32) = (8.0, -4.0);

/// One value on its way to `to`, from the distance `d` and the speed `v` at its start.
#[derive(Clone, Copy, Default)]
struct Axis {
    d: f64,
    v: f64,
    to: f64,
    omega: f64,
    zeta: f64,
}

impl Axis {
    fn new(from: f64, v: f64, to: f64) -> Self {
        let (omega, zeta) = if to >= from { GROW } else { SHRINK };
        Self { d: from - to, v, to, omega, zeta }
    }

    /// No overshoot, up or down.
    fn calm(from: f64, v: f64, to: f64) -> Self {
        let (omega, zeta) = SHRINK;
        Self { d: from - to, v, to, omega, zeta }
    }

    /// Place and speed `t` s after the start.
    fn at(&self, t: f64) -> (f64, f64) {
        let (w, z) = (self.omega, self.zeta);
        let decay = (-z * w * t).exp();
        if z >= 1.0 {
            let b = self.v + w * self.d;
            (self.to + decay * (self.d + b * t), decay * (b - w * self.d - w * b * t))
        } else {
            let (a, wd) = (z * w, w * (1.0 - z * z).sqrt());
            let b = (self.v + a * self.d) / wd;
            let (sin, cos) = (wd * t).sin_cos();
            (self.to + decay * (self.d * cos + b * sin), decay * ((wd * b - a * self.d) * cos - (a * b + wd * self.d) * sin))
        }
    }

    /// The time after which the value stays within `near` of the target.
    fn settles(&self, near: f64) -> f64 {
        (0..200).rev().map(|i| f64::from(i) * 0.01).find(|&t| (self.at(t).0 - self.to).abs() > near).map_or(0.0, |t| t + 0.01)
    }
}

/// Where the face sits in the selected slot of a section row (ui/shared/sections.slint, which owns the numbers): its
/// centre from the middle and the top of the body, and the pill around it from there.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Seat {
    pub x: f32,
    pub y: f32,
    pub left: f32,
    pub top: f32,
    pub w: f32,
    pub h: f32,
}

/// The face and its pill now. The default is the face where the body alone puts it: in the middle, with no pill.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Perch {
    pub seat: Seat,
    /// 0 = the place and size of the body's face, 1 = in the seat.
    pub on: f32,
}

impl Perch {
    /// At rest in a seat, or in the middle.
    pub fn rest(seat: Option<Seat>) -> Self {
        seat.map_or_else(Self::default, |seat| Self { seat, on: 1.0 })
    }
}

/// The seat that the face goes to; None: the middle. `shows`: an open panel has drawn. A page without a row gives a
/// seat of no width.
pub fn seat_for(shows: bool, ringing: bool, seat: Seat) -> Option<Seat> {
    (shows && !ringing && seat.w > 0.0).then_some(seat)
}

/// The way of the face from seat to seat: place, size and width of the pill on springs that do not overshoot.
#[derive(Clone, Copy, Default)]
pub struct Slide {
    to: Option<Seat>,
    /// Place from the middle, how far in the seat, width of the pill.
    axes: [Axis; 3],
    from: Perch,
    /// The height, the top and the other numbers that do not move: those of the last seat.
    last: Seat,
    start: f64,
    end: f64,
}

impl Slide {
    /// Place and speed of each value now.
    fn state(&self, now: f64) -> [(f64, f64); 3] {
        if now < self.start || now >= self.end {
            let p = self.at(now);
            return [p.seat.x, p.on, p.seat.w].map(|v| (f64::from(v), 0.0));
        }
        self.axes.map(|a| a.at(now - self.start))
    }

    /// The target, if it is a new one: springs from where the face is, at the speed it has.
    pub fn aim(&mut self, to: Option<Seat>, now: f64) -> bool {
        if to == self.to {
            return false;
        }
        let mut states = self.state(now);
        let (from, seen) = (self.at(now), states[1].0 > 0.0);
        self.to = to;
        self.last = to.unwrap_or(self.last);
        // A pill that does not show yet has its width at once.
        if !seen {
            states[2] = (f64::from(self.last.w), 0.0);
        }
        let goal = [to.map_or(0.0, |s| s.x), if to.is_some() { 1.0 } else { 0.0 }, self.last.w].map(f64::from);
        self.axes = std::array::from_fn(|i| Axis::calm(states[i].0, states[i].1, goal[i]));
        (self.from, self.start) = (from, now);
        let near = [0.3, 0.004, 0.3];
        self.end = now + self.axes.iter().zip(near).map(|(a, near)| a.settles(near)).fold(0.0, f64::max);
        true
    }

    /// Reduced motion: no slide; the face is there after `wait` s.
    pub fn jump(&mut self, to: Option<Seat>, now: f64, wait: f64) -> bool {
        if to == self.to {
            return false;
        }
        (self.from, self.start, self.end) = (self.at(now), now + wait, now + wait);
        self.to = to;
        self.last = to.unwrap_or(self.last);
        true
    }

    pub fn moving(&self, now: f64) -> bool {
        now < self.end
    }

    pub fn at(&self, now: f64) -> Perch {
        if now >= self.end {
            return Perch::rest(self.to);
        }
        if now < self.start {
            return self.from;
        }
        let [x, on, w] = self.axes.map(|a| a.at(now - self.start).0 as f32);
        Perch { seat: Seat { x, w, ..self.last }, on: on.clamp(0.0, 1.0) }
    }
}

#[derive(Clone, Copy)]
pub struct Motion {
    axes: [Axis; 4],
    to: Shape,
    /// When the springs start; before it the body squashes from `from`, or holds it.
    start: f64,
    from: Shape,
    squash: bool,
    began: f64,
    /// When the move is over.
    end: f64,
    /// The window that holds every frame of the move.
    room: (f32, f32),
}

fn values(s: Shape) -> [f64; 4] {
    [s.w, s.h, s.r, s.face].map(f64::from)
}

impl Motion {
    pub fn rest(at: Shape) -> Self {
        let axes = values(at).map(|v| Axis::new(v, 0.0, v));
        Self { axes, to: at, start: f64::NEG_INFINITY, from: at, squash: false, began: f64::NEG_INFINITY, end: f64::NEG_INFINITY, room: canvas(at) }
    }

    /// Place and speed of each value now.
    fn state(&self, now: f64) -> [(f64, f64); 4] {
        if now >= self.end {
            return values(self.to).map(|v| (v, 0.0));
        }
        if now < self.start {
            let mut out = values(self.from).map(|v| (v, 0.0));
            if self.squash {
                let k = std::f64::consts::FRAC_PI_2 / SQUASH_SECS;
                let (sin, cos) = (k * (now - self.began)).sin_cos();
                for (value, by) in out.iter_mut().zip([SQUASH.0, SQUASH.1]) {
                    *value = (value.0 + f64::from(by) * sin, f64::from(by) * k * cos);
                }
            }
            return out;
        }
        self.axes.map(|a| a.at(now - self.start))
    }

    /// Springs from the given states to `to`, after `wait` s in which the body is at `from`.
    fn go(&mut self, states: [(f64, f64); 4], to: Shape, now: f64, wait: f64, squash: bool) {
        let from = self.at(now);
        let goal = values(to);
        self.axes = std::array::from_fn(|i| Axis::new(states[i].0, states[i].1, goal[i]));
        (self.from, self.to, self.squash, self.began, self.start) = (from, to, squash, now, now + wait);
        let near = [0.3, 0.3, 0.3, 0.004];
        self.end = self.start + self.axes.iter().zip(near).map(|(a, near)| a.settles(near)).fold(0.0, f64::max);
        let (mut w, mut h) = canvas(to);
        let steps = ((self.end - now) * 200.0).ceil().max(1.0) as u32;
        for i in 0..=steps {
            let s = self.at(now + f64::from(i) * 0.005);
            (w, h) = (w.max((s.w + 14.0).ceil()), h.max((s.h + 10.0).ceil()));
        }
        self.room = (w, h);
    }

    /// Turns to a new target from where the body is, at the speed it has.
    pub fn aim(&mut self, to: Shape, now: f64) {
        self.go(self.state(now), to, now, 0.0, false);
    }

    /// Like `aim`; the closed pet at rest squashes first.
    pub fn open(&mut self, to: Shape, now: f64) {
        if self.moving(now) || self.to != CLOSED {
            return self.aim(to, now);
        }
        let squashed = Shape { w: CLOSED.w + SQUASH.0, h: CLOSED.h + SQUASH.1, ..CLOSED };
        self.go(values(squashed).map(|v| (v, 0.0)), to, now, SQUASH_SECS, true);
    }

    /// Reduced motion: no move; the body changes after `wait` s.
    pub fn jump(&mut self, to: Shape, now: f64, wait: f64) {
        let from = self.at(now);
        *self = Self { from, start: now + wait, end: now + wait, began: now, room: canvas(to), ..Self::rest(to) };
        let (a, b) = (canvas(from), canvas(to));
        self.room = (a.0.max(b.0), a.1.max(b.1));
    }

    pub fn moving(&self, now: f64) -> bool {
        now < self.end
    }

    pub fn target(&self) -> Shape {
        self.to
    }

    pub fn at(&self, now: f64) -> Shape {
        if now >= self.end {
            return self.to;
        }
        if now < self.start && !self.squash {
            return self.from;
        }
        let [w, h, r, face] = self.state(now).map(|s| s.0 as f32);
        // A turn at full speed may pass an end by a little: never smaller than the squash (or than the ends of this
        // move, for the tucked line), the face in its two sizes.
        let least = |closed: f32, a: f32, b: f32| closed.min(a).min(b);
        Shape {
            w: w.max(least(CLOSED.w, self.from.w, self.to.w)),
            h: h.max(least(CLOSED.h + SQUASH.1, self.from.h, self.to.h)),
            r: r.clamp(least(CLOSED.r, self.from.r, self.to.r), 32.0),
            face: face.clamp(0.0, 1.0),
        }
    }

    /// The window that holds every frame of this move.
    pub fn canvas(&self, now: f64) -> (f32, f32) {
        if self.moving(now) { self.room } else { canvas(self.to) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Shape = panel(470.0, 224.0);
    const SETTINGS: Shape = panel(470.0, 368.0);

    fn frames(m: &Motion, from: f64) -> impl Iterator<Item = (f64, Shape)> {
        (0..=1000).map(move |i| (from + f64::from(i) * 0.001, m.at(from + f64::from(i) * 0.001)))
    }

    #[test]
    fn opening_overshoots_a_little_and_is_near_full_size_after_250_ms() {
        let mut m = Motion::rest(CLOSED);
        m.open(HOME, 0.0);
        let peak = frames(&m, 0.0).map(|f| f.1.h).fold(0.0, f32::max);
        assert!(peak > HOME.h * 1.01 && peak < HOME.h * 1.05, "{peak}");
        assert!(m.at(0.25).h > HOME.h * 0.97 && m.at(0.25).w > HOME.w * 0.97, "{:?}", m.at(0.25));
        assert!(m.at(0.05).h < CLOSED.h, "squash");
        assert_eq!(m.at(1.0), HOME);
        assert!(!m.moving(1.0));
    }

    #[test]
    fn closing_is_calm_and_quick() {
        let mut m = Motion::rest(HOME);
        m.aim(CLOSED, 0.0);
        let mut last = HOME.h;
        for (_, s) in frames(&m, 0.0) {
            assert!(s.h <= last + 0.001 && s.h >= CLOSED.h);
            last = s.h;
        }
        assert!(m.at(0.25).h < CLOSED.h + 0.1 * (HOME.h - CLOSED.h));
        assert!(!m.moving(0.6));
    }

    #[test]
    fn a_turn_at_any_time_has_no_jump_and_every_frame_fits_its_window() {
        for turn in [0.01, 0.05, 0.08, 0.12, 0.2, 0.3, 0.45] {
            for (from, to, back) in [(CLOSED, HOME, CLOSED), (HOME, CLOSED, HOME), (HOME, SETTINGS, HOME), (SETTINGS, CLOSED, HOME), (CLOSED, SETTINGS, CLOSED)] {
                let mut m = Motion::rest(from);
                m.open(to, 0.0);
                let (before, speed) = (m.at(turn), m.state(turn)[1].1);
                m.aim(back, turn);
                let after = m.at(turn);
                assert!((after.h - before.h).abs() < 0.01 && (after.w - before.w).abs() < 0.01, "{before:?} {after:?}");
                // The speed is kept (the squash has its own).
                assert!((m.state(turn)[1].1 - speed).abs() < 1.0);
                let (cw, ch) = m.canvas(turn);
                for (t, s) in frames(&m, turn).filter(|f| m.moving(f.0)) {
                    assert!(s.w + 12.0 <= cw && s.h + 8.0 <= ch, "{t} {s:?} in {cw}x{ch}");
                }
                assert_eq!(m.at(turn + 1.5), back);
            }
        }
    }

    #[test]
    fn the_line_of_a_tucked_mimi_is_reached_smoothly_from_every_side() {
        for (from, to) in [
            (CLOSED, TUCKED),
            (TUCKED, CLOSED),
            (TUCKED, TUCKED_HOVER),
            (TUCKED_HOVER, TUCKED),
            (TUCKED, HOME),
            (HOME, TUCKED),
            (SETTINGS, TUCKED),
            (CLOSED, STRIP),
            (STRIP, CLOSED),
            (STRIP, TUCKED),
            (TUCKED, STRIP),
            (STRIP, HOME),
            (HOME, STRIP),
        ] {
            let mut m = Motion::rest(from);
            m.aim(to, 0.0);
            let mut last = m.at(0.0);
            for (t, s) in frames(&m, 0.0) {
                assert!((s.h - last.h).abs() < 12.0 && (s.w - last.w).abs() < 14.0, "a jump {from:?} {to:?} at {t}: {last:?} {s:?}");
                // The closed body is a little narrower than the line.
                assert!(s.h >= TUCKED.h && s.w >= TUCKED.w.min(CLOSED.w) && s.r >= TUCKED.r);
                let (cw, ch) = m.canvas(t);
                assert!(!m.moving(t) || s.w + 12.0 <= cw && s.h + 8.0 <= ch, "{t} {s:?} in {cw}x{ch}");
                last = s;
            }
            assert_eq!(m.at(1.5), to);
        }
        assert_eq!(canvas(TUCKED), CLOSED_CANVAS);
        // A turn in the middle of a tuck.
        let mut m = Motion::rest(CLOSED);
        m.aim(TUCKED, 0.0);
        let before = m.at(0.08);
        m.aim(CLOSED, 0.08);
        assert!((m.at(0.08).h - before.h).abs() < 0.01);
    }

    const FIRST: Seat = Seat { x: -190.0, y: 27.5, left: -29.0, top: -15.5, w: 110.0, h: 32.0 };
    const LAST: Seat = Seat { x: 120.0, w: 128.0, ..FIRST };

    #[test]
    fn the_face_has_a_seat_on_a_shown_row_page_only() {
        assert_eq!(seat_for(true, false, FIRST), Some(FIRST));
        // A page without a row, the blank page under a card too.
        assert_eq!(seat_for(true, false, Seat::default()), None, "no row");
        // Closed, on a strip, or a panel that has not drawn: nothing shows yet.
        assert_eq!(seat_for(false, false, FIRST), None, "closed");
        assert_eq!(seat_for(true, true, FIRST), None, "an alarm rings");
        assert_eq!(Slide::default().at(0.0), Perch::default());
    }

    #[test]
    fn the_face_slides_without_a_jump_or_overshoot_and_the_slide_ends() {
        let mut s = Slide::default();
        assert!(s.aim(Some(FIRST), 0.0));
        assert!(!s.aim(Some(FIRST), 0.1), "the same seat starts nothing");
        assert_eq!(s.at(1.0), Perch { seat: FIRST, on: 1.0 });
        assert!(!s.moving(1.0));
        assert!(s.aim(Some(LAST), 1.0));
        let mut last = s.at(1.0);
        for i in 1..=600 {
            let at = s.at(1.0 + f64::from(i) * 0.001);
            assert!(at.seat.x >= last.seat.x - 0.001 && at.seat.x <= LAST.x && at.seat.x - last.seat.x < 12.0, "{last:?} {at:?}");
            assert!(at.on == 1.0 && at.seat.w <= LAST.w);
            last = at;
        }
        // A turn on the way keeps the place.
        let mut s = Slide::default();
        s.aim(Some(FIRST), 0.0);
        let before = s.at(0.08);
        assert!(s.moving(0.08) && before.seat.x < 0.0 && before.seat.x > FIRST.x && before.on > 0.0 && before.on < 1.0);
        s.aim(None, 0.08);
        assert!((s.at(0.08).seat.x - before.seat.x).abs() < 0.01 && (s.at(0.08).on - before.on).abs() < 0.001);
        assert!(!s.moving(0.7));
        assert_eq!(s.at(0.7), Perch::default(), "in the middle again, as if there had been no row");
    }

    #[test]
    fn reduced_motion_puts_the_face_in_its_seat_in_one_step() {
        let mut s = Slide::default();
        assert!(s.jump(Some(FIRST), 0.0, 0.0));
        assert_eq!((s.at(0.0), s.moving(0.0)), (Perch::rest(Some(FIRST)), false));
        s.jump(Some(LAST), 1.0, 0.0);
        assert_eq!((s.at(1.0), s.moving(1.0)), (Perch::rest(Some(LAST)), false));
        // A close: the content fades first, the face moves with the body.
        s.jump(None, 2.0, 0.1);
        assert_eq!((s.at(2.05), s.at(2.11)), (Perch::rest(Some(LAST)), Perch::default()));
        assert!(s.moving(2.05) && !s.moving(2.11));
    }

    #[test]
    fn reduced_motion_changes_the_size_in_one_step() {
        let mut m = Motion::rest(HOME);
        m.jump(CLOSED, 0.0, 0.1);
        assert_eq!((m.at(0.05), m.at(0.11)), (HOME, CLOSED));
        assert!(m.moving(0.05) && !m.moving(0.11));
    }
}
