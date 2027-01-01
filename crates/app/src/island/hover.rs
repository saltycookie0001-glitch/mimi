//! Closed Mimi opens when the pointer rests on her. The decision is pure (`Dwell`); the timer runs only while the
//! pointer is on her.

use super::{Island, alarm_on};
use crate::events::{self, Ev};
use crate::log::note;
use crate::panels::{self as table, PANELS};
use crate::{notice, panel, win};
use slint::{Timer, TimerMode};
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

/// How long the pointer stays on her, without a break, before she opens.
const REST: Duration = Duration::from_millis(120);
/// The section of the first hover of a run.
const FIRST: &str = "today";
const MUSIC_PAGE: &str = "spotify";

#[derive(Default, PartialEq, Debug)]
enum State {
    #[default]
    Away,
    Resting,
    /// Closed under the pointer: it has to leave once.
    Blocked,
}

#[derive(PartialEq, Debug)]
enum Clock {
    Keep,
    Start,
    Stop,
}

#[derive(Default)]
struct Dwell(State);

impl Dwell {
    /// The pointer is on the closed body (`on`) or not.
    fn moved(&mut self, on: bool) -> Clock {
        match (&self.0, on) {
            (State::Away, true) => {
                self.0 = State::Resting;
                Clock::Start
            }
            (State::Resting, false) => {
                self.0 = State::Away;
                Clock::Stop
            }
            (State::Blocked, false) => {
                self.0 = State::Away;
                Clock::Keep
            }
            _ => Clock::Keep,
        }
    }

    /// The rest time is over. True: open. When something stands in the way, the next move starts again.
    fn rested(&mut self, bars: Bars) -> bool {
        if self.0 != State::Resting {
            return false;
        }
        self.0 = State::Away;
        !bars.any()
    }

    /// A panel closed (or she came back from the line), with the pointer on her or not.
    fn closed(&mut self, on: bool) {
        self.0 = if on { State::Blocked } else { State::Away };
    }
}

/// What stands in the way of an opening by hover.
#[derive(Default, Clone, Copy)]
struct Bars {
    /// A mouse button is held; a drag of files holds one too.
    button: bool,
    /// A full-screen app.
    covered: bool,
    tucked: bool,
    parked: bool,
    ringing: bool,
    card: bool,
    /// A panel is open already.
    open: bool,
}

impl Bars {
    fn any(self) -> bool {
        self.button || self.covered || self.tucked || self.parked || self.ringing || self.card || self.open
    }
}

/// A song plays, also when the strip shows something that ranks above it.
fn music() -> bool {
    crate::panels::spotify::media_now().is_some_and(|(title, playing, _)| crate::strip::song(&title, playing).is_some())
}

fn pick(music: bool, last: Option<usize>) -> Option<usize> {
    if music { table::index(MUSIC_PAGE) } else { last.or_else(|| table::index(FIRST)) }
}

/// The section that a page belongs to: the panel under Home. None for Home and for the card page.
fn section(mut page: usize) -> Option<usize> {
    if Some(page) == table::index(notice::HOST) {
        return None;
    }
    loop {
        let parent = table::index(PANELS[page].parent?)?;
        if PANELS[parent].parent.is_none() {
            return Some(page);
        }
        page = parent;
    }
}

#[derive(Default)]
pub(super) struct Hover {
    dwell: Dwell,
    timer: Timer,
    /// The open panel came by hover, not by a click or a key.
    pub opened_by_hover: bool,
    /// The last section used in this run.
    last: Option<usize>,
}

impl Island {
    /// The point is on the body of closed Mimi, and no other window is over it.
    fn on_body(&self, at: (i32, i32)) -> bool {
        let (l, body) = (self.layout, self.rest_shape());
        let px = |v: f32| (v * l.scale).round() as i32;
        let (x, w, h) = (l.x + (l.w - px(body.w)) / 2, px(body.w), px(body.h));
        (x..x + w).contains(&at.0) && (l.y..l.y + h).contains(&at.1) && self.is_ours(at)
    }

    fn bars(&self) -> Bars {
        Bars {
            button: win::button_held(),
            covered: self.host.covered,
            tucked: self.tuck.on,
            parked: self.parked.is_some(),
            ringing: alarm_on() || mimi_core::alarms::RINGING.load(SeqCst),
            card: notice::waiting(),
            open: self.page.is_some(),
        }
    }

    /// Each move of the pointer.
    pub(super) fn dwell_move(&mut self, at: (i32, i32)) {
        let on = self.page.is_none() && !self.tuck.on && self.on_body(at);
        match self.hover.dwell.moved(on) {
            Clock::Start => {
                note!("hover: on her");
                self.hover.timer.start(TimerMode::SingleShot, REST, || events::push(Ev::HoverRest));
            }
            Clock::Stop => {
                note!("hover: left");
                self.hover.timer.stop();
            }
            Clock::Keep => {}
        }
    }

    pub(super) fn dwell_over(&mut self) {
        let bars = self.bars();
        // Something may have come over her since the last move.
        let still = self.cursor.filter(|at| self.on_body(*at));
        if !self.hover.dwell.rested(bars) {
            return;
        }
        let Some((at, page)) = still.zip(pick(music(), self.hover.last)) else { return };
        // In the panel's px: a click right after the opening must not close it.
        let (l, scale) = (self.layout, f64::from(self.layout.scale));
        let x = f64::from(panel::WIDTH) / 2.0 + f64::from(at.0 - l.x) / scale - f64::from(l.canvas_w) / 2.0;
        self.open(page, (x, f64::from(at.1 - l.y) / scale));
        if self.page.is_some() {
            self.hover.opened_by_hover = true;
            note!("opened by hover");
        }
    }

    /// A panel opens or changes: the wait is over, and its section is remembered.
    pub(super) fn dwell_page(&mut self, page: usize) {
        self.hover.timer.stop();
        if !(PANELS[page].def.pinned)()
            && let Some(section) = section(page)
        {
            self.hover.last = Some(section);
        }
    }

    /// Nothing opens by hover again until the pointer has left the body once.
    pub(super) fn dwell_closed(&mut self) {
        self.hover.timer.stop();
        self.hover.opened_by_hover = false;
        let on = self.cursor.is_some_and(|at| self.on_body(at));
        self.hover.dwell.closed(on);
        if on {
            note!("hover: waits for the pointer to leave");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rest_opens_and_a_quick_pass_does_not() {
        assert_eq!(REST, Duration::from_millis(120));
        let mut d = Dwell::default();
        assert_eq!(d.moved(true), Clock::Start);
        assert_eq!(d.moved(true), Clock::Keep, "a move on her is no break");
        assert!(d.rested(Bars::default()));

        assert_eq!(d.moved(true), Clock::Start);
        assert_eq!(d.moved(false), Clock::Stop);
        assert!(!d.rested(Bars::default()));
    }

    #[test]
    fn no_clock_runs_while_the_pointer_is_away() {
        let mut d = Dwell::default();
        assert_eq!(d.moved(false), Clock::Keep);
        d.closed(false);
        assert_eq!(d.moved(false), Clock::Keep);
    }

    #[test]
    fn after_a_close_the_pointer_leaves_once_first() {
        let mut d = Dwell::default();
        d.closed(true);
        assert_eq!(d.moved(true), Clock::Keep);
        assert!(!d.rested(Bars::default()));
        d.moved(false);
        assert_eq!(d.moved(true), Clock::Start);

        // Closed with the pointer elsewhere: the next visit counts.
        d.closed(false);
        assert_eq!(d.moved(true), Clock::Start);
    }

    #[test]
    fn nothing_opens_over_a_button_a_drag_full_screen_the_line_a_ring_or_a_card() {
        let none = Bars::default();
        for bars in [
            Bars { button: true, ..none },
            Bars { covered: true, ..none },
            Bars { tucked: true, ..none },
            Bars { parked: true, ..none },
            Bars { ringing: true, ..none },
            Bars { card: true, ..none },
            Bars { open: true, ..none },
        ] {
            let mut d = Dwell::default();
            d.moved(true);
            assert!(!d.rested(bars));
            assert_eq!(d.moved(true), Clock::Start, "the next move tries again");
        }
    }

    #[test]
    fn music_then_the_last_section_then_tasks() {
        let at = table::index;
        assert_eq!(pick(true, at("shelf")), at("spotify"));
        assert_eq!(pick(false, at("shelf")), at("shelf"));
        assert_eq!(pick(false, None), at("today"));
        let of = |name| section(at(name).unwrap());
        assert_eq!(of("today-all"), at("today"));
        assert_eq!(of("shelf"), at("shelf"));
        assert_eq!((of("home"), of("card-host")), (None, None));
    }
}
