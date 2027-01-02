//! Tucked away to the screen edge: a thin line that stays until the owner pulls it down (mimi-1.2 gesture.ts, state
//! "tucked"). A ring and the cards that cannot wait still show over it, then the line is there again. Never saved: a
//! restart starts untucked.

use super::{Island, alarm_on};
use crate::events::{self, Ev};
use crate::host::{self, Sig};
use crate::log::note;
use crate::motion::{Shape, TUCKED, TUCKED_HOVER, canvas};
use crate::panels as table;
use crate::{notice, win};
use slint::{Timer, TimerMode};
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

/// The line stays big this long after the cursor left it (main.ts setHover).
const LEAVE: Duration = Duration::from_millis(450);
/// The cursor takes the line this far around it, logical px (main.ts checkHover).
const CATCH: f32 = 8.0;

/// The window that the click window is centred in: that of the picture at rest. Near a screen edge a narrower one
/// would be clamped to another place.
fn hit_canvas(rest: Shape) -> (f32, f32) {
    canvas(rest)
}

#[derive(Default)]
pub(super) struct Tuck {
    pub on: bool,
    /// A ring came out over the line.
    rang: bool,
    hover: bool,
    leave: Timer,
}

impl Island {
    /// The body when no panel is open.
    pub(super) fn rest_shape(&self) -> Shape {
        match (self.tuck.on, self.tuck.hover) {
            (false, _) => self.closed_shape(),
            (true, false) => TUCKED,
            (true, true) => TUCKED_HOVER,
        }
    }

    /// The click window over the body at rest.
    pub(super) fn show_rest_hit(&self) {
        let mut body = self.rest_shape();
        if self.tuck.on {
            (body.w, body.h) = (body.w + 2.0 * CATCH, body.h + CATCH);
        }
        match win::place(self.offset, hit_canvas(self.rest_shape())) {
            Ok(picture) => self.windows.show_hit(picture, body),
            Err(e) => note!("place failed: {e}"),
        }
    }

    fn apply_tuck(&mut self) {
        win::set_tucked(self.tuck.on);
        notice::set_tucked(self.tuck.on);
    }

    /// To the body at rest, when no panel is up.
    fn settle(&mut self) {
        if self.page.is_none() {
            let now = self.now();
            self.aim(self.rest_shape(), now);
            self.show_rest_hit();
        }
    }

    /// Not during a ring, and not over typed input or running work: that panel only comes to the front.
    pub(super) fn tuck(&mut self) {
        if self.tuck.on || alarm_on() || mimi_core::alarms::RINGING.load(SeqCst) || self.keeps_held() {
            return;
        }
        self.tuck.on = true;
        self.apply_tuck();
        note!("tucked");
        if self.page.is_some() {
            self.close("tuck");
        } else {
            self.settle();
        }
    }

    /// Back again; `pat`: she is glad, as after a pull or the hotkey.
    pub(super) fn untuck(&mut self, pat: bool) {
        if !self.tuck.on {
            return;
        }
        self.tuck.leave.stop();
        (self.tuck.on, self.tuck.hover) = (false, false);
        self.apply_tuck();
        note!("untucked");
        let now = self.now();
        self.pet.keep_awake(now);
        if pat {
            self.pet.pat(now);
        }
        self.settle();
        self.dwell_closed();
        // The cards that waited.
        events::push(Ev::Cards);
    }

    /// Ctrl+Alt+M.
    pub(super) fn toggle_tuck(&mut self) {
        if self.tuck.on {
            self.untuck(true);
        } else {
            self.tuck();
        }
    }

    /// After each turn. The face of a panel over the line lives as always; only the line itself has none. A ring that
    /// was stopped from outside its panel (the tray) leaves no panel open over the line.
    pub(super) fn tuck_turn(&mut self) {
        self.pet.tucked = self.tuck.on && self.page.is_none();
        let rings = alarm_on();
        if std::mem::replace(&mut self.tuck.rang, rings) && !rings && self.tuck.on && self.page == table::index("alarm") {
            self.close("ring over");
        }
    }

    pub(super) fn hover(&mut self, over: bool) {
        if !self.tuck.on {
            return;
        }
        if over {
            self.tuck.leave.stop();
            if !std::mem::replace(&mut self.tuck.hover, true) {
                self.settle();
            }
        } else if self.tuck.hover {
            self.tuck.leave.start(TimerMode::SingleShot, LEAVE, || host::post(Sig::Unhover));
        }
    }

    pub(super) fn unhover(&mut self) {
        if std::mem::take(&mut self.tuck.hover) {
            self.settle();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::{CLOSED, STRIP};

    #[test]
    fn the_click_window_lies_over_the_body_also_at_the_screen_edges() {
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            for offset in [-2000.0, -900.0, -500.0, 0.0, 500.0, 900.0, 2000.0] {
                for rest in [CLOSED, STRIP, TUCKED, TUCKED_HOVER] {
                    let at = |c| {
                        let l = win::placed((0, 0, 1920, scale), offset, c);
                        l.x + (l.w - (rest.w * scale).round() as i32) / 2
                    };
                    assert_eq!(at(hit_canvas(rest)), at(canvas(rest)), "{scale} {offset} {}", rest.w);
                }
            }
        }
    }
}
