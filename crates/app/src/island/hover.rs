//! Closed Mimi opens when the pointer rests on her, and a panel that came so closes when the pointer leaves it. The
//! decisions are pure (`Dwell`, `Away`). The first timer runs only while the pointer is on closed Mimi, the second only
//! while such a panel is open and the pointer is off it.

use super::{Island, alarm_on};
use crate::events::{self, Ev};
use crate::log::note;
use crate::panels::{self as table, PANELS};
use crate::{Nav, notice, panel, win};
use slint::ComponentHandle;
use slint::{Timer, TimerMode};
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

/// How long the pointer stays on her, without a break, before she opens.
const REST: Duration = Duration::from_millis(120);
/// How long the pointer is off a panel that came by hover, without a break, before it closes.
const GRACE: Duration = Duration::from_millis(300);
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

/// What keeps a panel open that came by hover. While one holds, it is looked at again after each GRACE.
#[derive(Default, Clone, Copy)]
struct Keeps {
    /// A text field has the focus.
    typing: bool,
    /// Def::hold, a page set aside, or typed text that closing would drop.
    unsaved: bool,
    /// A pinned page or a ringing alarm.
    pinned: bool,
    /// A mouse button is held, on a slider for one.
    button: bool,
    /// A file is dragged out of the shelf or over Mimi.
    drag: bool,
    /// A file dialog of Mimi.
    dialog: bool,
    card: bool,
}

impl Keeps {
    fn why(self) -> Option<&'static str> {
        let all = [
            (self.typing, "a field has the focus"),
            (self.unsaved, "unsaved work"),
            (self.pinned, "pinned or ringing"),
            (self.button, "a button is held"),
            (self.drag, "a drag"),
            (self.dialog, "a file dialog"),
            (self.card, "a card"),
        ];
        all.into_iter().find_map(|(on, why)| on.then_some(why))
    }
}

#[derive(PartialEq, Debug)]
enum Verdict {
    Stay,
    /// The pointer is off, but something keeps the panel: look again.
    Wait(&'static str),
    Close,
}

/// The pointer and the open panel.
#[derive(Default)]
struct Away {
    /// The panel came by hover, not by a click, a key, the tray, a card or a ring.
    by_hover: bool,
    /// The pointer is off it and the clock runs.
    off: bool,
}

impl Away {
    /// The pointer moved; `off`: it is not on the panel.
    fn moved(&mut self, off: bool) -> Clock {
        let off = self.by_hover && off;
        match (std::mem::replace(&mut self.off, off), off) {
            (false, true) => Clock::Start,
            (true, false) => Clock::Stop,
            _ => Clock::Keep,
        }
    }

    /// The grace time is over.
    fn over(&mut self, off: bool, keeps: Keeps) -> Verdict {
        if !(self.by_hover && self.off && off) {
            self.off = false;
            return Verdict::Stay;
        }
        keeps.why().map_or(Verdict::Close, Verdict::Wait)
    }
}

/// The open page holds typed text that closing would drop or hide.
fn typed_on(page: Option<usize>) -> bool {
    let on = |name| page == table::index(name);
    (on("today") || on("today-all")) && table::today::unkept() || on("meeting") && table::meeting::typed() || on("alarm") && table::alarm::typed() || on("shelf") && table::shelf::typed()
}

/// A song plays, also when the strip shows something that ranks above it.
fn music() -> bool {
    crate::panels::spotify::media_now().is_some_and(|(title, playing, _)| crate::strip::song(&title, playing).is_some())
}

fn pick(music: bool, last: Option<usize>) -> Option<usize> {
    if music { table::index(MUSIC_PAGE) } else { last.or_else(|| table::index(FIRST)) }
}

/// The page of a click on closed Mimi. `panel`: the page of a panel on its way out; `waiting`: a card waits for its
/// answer; `section`: what hover would open.
fn click_page(panel: Option<usize>, waiting: bool, alarm: bool, reward: bool, section: Option<usize>) -> usize {
    let page = match panel {
        // An answered card page turns into the section.
        Some(page) if Some(page) == table::index(notice::HOST) && !waiting => section,
        Some(page) => Some(page),
        None if alarm => table::index("alarm"),
        None if reward => table::index("kiln"),
        None => section,
    };
    page.unwrap_or(0)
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

/// A position of the pointer that was not seen yet. Raw input can be read before the cursor has moved, and
/// WM_MOUSEMOVE also comes without a movement: both count only by what differs.
pub(super) fn news(read: Option<(i32, i32)>, known: Option<(i32, i32)>) -> Option<(i32, i32)> {
    read.filter(|at| Some(*at) != known)
}

#[derive(Default)]
pub(super) struct Hover {
    dwell: Dwell,
    timer: Timer,
    away: Away,
    leave: Timer,
    /// What kept the panel at the last look, for the log.
    kept: Option<&'static str>,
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

    /// The pointer is off the panel that came by hover.
    fn off_panel(&self) -> bool {
        self.hover.away.by_hover && self.page.is_some() && self.cursor.is_some_and(|at| !self.is_ours(at))
    }

    fn wait_to_close(&self) {
        self.hover.leave.start(TimerMode::SingleShot, GRACE, || events::push(Ev::HoverAway));
    }

    /// The open panel is the owner's now: a click, a key, the tray, a card or a ring opened it, or they asked for it.
    pub(super) fn hover_ends(&mut self) {
        self.hover.leave.stop();
        (self.hover.away, self.hover.kept) = (Away::default(), None);
    }

    fn keeps(&self) -> Keeps {
        Keeps {
            typing: self.panel.as_ref().is_some_and(|p| p.ui.global::<Nav>().get_in_field()),
            unsaved: self.parked.is_some() || self.page.is_some_and(|p| (PANELS[p].def.hold)()) || typed_on(self.page),
            pinned: alarm_on() || mimi_core::alarms::RINGING.load(SeqCst),
            button: win::button_held(),
            drag: table::shelf::dragging(),
            dialog: panel::hwnd().is_some_and(win::under_dialog),
            card: notice::waiting() || notice::shown().is_some(),
        }
    }

    /// Where the cursor is now; a position that a test gave stays.
    fn now_at(&self) -> Option<(i32, i32)> {
        if self.faked { self.cursor } else { win::cursor_pos().or(self.cursor) }
    }

    /// A clock ran out: the last move may not have been seen yet.
    fn catch_up(&mut self) {
        if let Some(at) = news(self.now_at(), self.cursor) {
            self.look(at, self.now());
        }
    }

    /// The pointer has been off the panel for GRACE.
    pub(super) fn away_over(&mut self) {
        self.catch_up();
        let (off, keeps) = (self.off_panel(), self.keeps());
        match self.hover.away.over(off, keeps) {
            Verdict::Wait(why) => {
                if self.hover.kept.replace(why) != Some(why) {
                    note!("hover: stays, {why}");
                }
                self.wait_to_close();
            }
            Verdict::Close => self.close("pointer left"),
            Verdict::Stay => {}
        }
    }

    /// The page that a click on closed Mimi opens.
    pub(super) fn click_target(&self) -> usize {
        let panel = self.panel.as_ref().map(|p| p.ui.get_page() as usize);
        click_page(panel, notice::waiting(), self.strip.alarm_shown(), table::kiln::reward_due(), pick(music(), self.hover.last))
    }

    /// Each move of the pointer.
    pub(super) fn dwell_move(&mut self, at: (i32, i32)) {
        let off = self.off_panel();
        match self.hover.away.moved(off) {
            Clock::Start => {
                note!("hover: off the panel");
                self.wait_to_close();
            }
            Clock::Stop => {
                note!("hover: back on the panel");
                self.hover.leave.stop();
                self.hover.kept = None;
            }
            Clock::Keep => {}
        }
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
        self.catch_up();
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
            self.hover.away.by_hover = true;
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
        self.hover_ends();
        // Else a late position would pass for a movement when the hit window comes under the pointer.
        self.cursor = self.now_at();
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

    /// One look at the pointer, as Ev::Mouse does it. `read`: a position and whether it is on her.
    fn look(d: &mut Dwell, known: &mut Option<(i32, i32)>, read: ((i32, i32), bool)) -> Option<Clock> {
        let at = news(Some(read.0), *known)?;
        *known = Some(at);
        Some(d.moved(read.1))
    }

    const OFF: ((i32, i32), bool) = ((960, 312), false);
    const ON: ((i32, i32), bool) = ((960, 12), true);

    #[test]
    fn a_last_move_that_only_the_window_message_shows_opens() {
        let (mut d, mut known) = (Dwell::default(), None);
        look(&mut d, &mut known, OFF);
        // Raw input of the last move still reads the position before it.
        assert_eq!(look(&mut d, &mut known, OFF), None);
        // WM_MOUSEMOVE, after the cursor has moved.
        assert_eq!(look(&mut d, &mut known, ON), Some(Clock::Start));
        assert!(d.rested(Bars::default()));
    }

    #[test]
    fn a_message_without_a_movement_does_not_open() {
        let (mut d, mut known) = (Dwell::default(), Some(ON.0));
        assert_eq!(look(&mut d, &mut known, ON), None);
        assert!(!d.rested(Bars::default()));

        // Closed with the pointer on her: closed until it has left.
        d.closed(true);
        assert_eq!(look(&mut d, &mut known, ON), None);
        assert_eq!(look(&mut d, &mut known, ((961, 12), true)), Some(Clock::Keep));
        assert!(!d.rested(Bars::default()));
        look(&mut d, &mut known, OFF);
        assert_eq!(look(&mut d, &mut known, ON), Some(Clock::Start));
    }

    #[test]
    fn a_fast_pass_with_a_late_last_move_does_not_open() {
        let (mut d, mut known) = (Dwell::default(), None);
        assert_eq!(look(&mut d, &mut known, ON), Some(Clock::Start));
        // Gone with one move; the look when the rest time is over finds it.
        assert_eq!(look(&mut d, &mut known, OFF), Some(Clock::Stop));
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

    /// A panel that came by hover, with the pointer just gone off it.
    fn left() -> Away {
        let mut a = Away { by_hover: true, off: false };
        assert_eq!(a.moved(true), Clock::Start);
        a
    }

    #[test]
    fn a_leave_closes_a_hover_panel_and_a_short_leave_does_not() {
        assert_eq!(GRACE, Duration::from_millis(300));
        let mut a = left();
        assert_eq!(a.moved(true), Clock::Keep, "a move off it is no break");
        assert_eq!(a.over(true, Keeps::default()), Verdict::Close);

        let mut a = left();
        assert_eq!(a.moved(false), Clock::Stop);
        assert_eq!(a.over(false, Keeps::default()), Verdict::Stay);
        assert_eq!(a.moved(true), Clock::Start, "the grace time begins anew");
        // Back on it without a move (the panel grew under the pointer).
        assert_eq!(a.over(false, Keeps::default()), Verdict::Stay);
    }

    #[test]
    fn each_thing_to_lose_keeps_it_open_until_it_ends() {
        let none = Keeps::default();
        for keeps in [
            Keeps { typing: true, ..none },
            Keeps { unsaved: true, ..none },
            Keeps { pinned: true, ..none },
            Keeps { button: true, ..none },
            Keeps { drag: true, ..none },
            Keeps { dialog: true, ..none },
            Keeps { card: true, ..none },
        ] {
            let mut a = left();
            let why = keeps.why().unwrap();
            assert_eq!(a.over(true, keeps), Verdict::Wait(why));
            assert_eq!(a.over(true, keeps), Verdict::Wait(why), "still there at the next look");
            assert_eq!(a.over(true, none), Verdict::Close, "{why}");
        }
    }

    /// The pointer leaves the page of this name: what the panel does.
    fn leave(name: &str) -> Verdict {
        left().over(true, Keeps { unsaved: typed_on(table::index(name)), ..Keeps::default() })
    }

    #[test]
    fn a_new_alarm_form_keeps_the_alarm_page_open() {
        table::alarm::test_form(true);
        assert_eq!(leave("alarm"), Verdict::Wait("unsaved work"));
        assert_eq!(leave("home"), Verdict::Close, "the form is not on this page");
        table::alarm::test_form(false);
        assert_eq!(leave("alarm"), Verdict::Close);
    }

    #[test]
    fn an_unsaved_quick_note_keeps_the_shelf_open() {
        table::shelf::test_draft("milk");
        assert_eq!(leave("shelf"), Verdict::Wait("unsaved work"));
        assert_eq!(leave("home"), Verdict::Close, "the note is not on this page");
        table::shelf::drop_draft();
        assert_eq!(leave("shelf"), Verdict::Close);
    }

    #[test]
    fn only_a_hover_opening_closes_by_leaving() {
        // Click, hotkey, tray, notice card and ring all go through Island::open, which starts from this.
        let mut a = Away::default();
        assert_eq!(a.moved(true), Clock::Keep);
        assert_eq!(a.over(true, Keeps::default()), Verdict::Stay);
        // Hover: dwell_over marks it after open.
        a.by_hover = true;
        assert_eq!(a.moved(true), Clock::Start);
        // A hotkey or the tray on the panel that hover opened (Island::hover_ends): it is the owner's now.
        a = Away::default();
        assert_eq!(a.over(true, Keeps::default()), Verdict::Stay);
        assert_eq!(a.moved(true), Clock::Keep);
    }

    #[test]
    fn a_click_during_the_open_delay_is_a_click_opening() {
        let (mut d, mut a) = (Dwell::default(), Away::default());
        assert_eq!(d.moved(true), Clock::Start);
        // The click opens the panel; a rest that was queued already comes after it.
        assert!(!d.rested(Bars { open: true, ..Bars::default() }));
        assert_eq!(a.moved(true), Clock::Keep);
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

    #[test]
    fn a_click_opens_what_hover_would() {
        let at = table::index;
        let click = |music, last| click_page(None, false, false, false, pick(music, last));
        assert_eq!(Some(click(true, at("shelf"))), at("spotify"), "a song plays");
        assert_eq!(Some(click(false, at("shelf"))), at("shelf"), "the last section");
        assert_eq!(Some(click(false, None)), at("today"), "the first time");
    }

    #[test]
    fn the_alarm_countdown_and_a_kiln_reward_rank_above_a_song() {
        let at = table::index;
        let song = pick(true, None);
        assert_eq!(Some(click_page(None, false, true, true, song)), at("alarm"));
        assert_eq!(Some(click_page(None, false, false, true, song)), at("kiln"));
    }

    #[test]
    fn a_panel_on_its_way_out_turns_back_and_an_answered_card_does_not() {
        let at = table::index;
        let section = at("shelf");
        assert_eq!(Some(click_page(at("meeting"), false, true, true, section)), at("meeting"));
        assert_eq!(Some(click_page(at("card-host"), true, false, false, section)), at("card-host"));
        assert_eq!(Some(click_page(at("card-host"), false, true, true, section)), section);
    }
}
