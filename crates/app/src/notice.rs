//! Cards that open by themselves over whatever Mimi shows. A panel posts a card with its own id; its `Def` gives the
//! words (`card`) and takes the answer (`answer`). app.slint draws the card over the open page, which stays as it is
//! under it, or on the blank page "card-host" over a closed Mimi. All of it runs on the UI thread.

use crate::events::{self, Ev};
use crate::panels::{self, Ctx, PANELS};
use crate::{CardHostData, PanelWindow, ShelfData, TodayData};
use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::time::Duration;

/// Where the card starts in the window, under the face; the shelf puts it lower, under its note field.
pub const TOP: f32 = 56.0;
const TODAY_EDIT_TOP: f32 = 182.0;
/// The white paper of the phone link's code ends at x 188 (shelf.slint).
const BESIDE_CODE: f32 = 204.0;

/// The row of panels.list that a card opens over a closed Mimi.
pub const HOST: &str = "card-host";

pub struct Card {
    pub text: String,
    /// 0 to 2 answers; every card has its own close key too.
    pub keys: Vec<String>,
    /// None: it stays until answered.
    pub secs: Option<u32>,
}

/// Oldest first: (panels.list name, the panel's own id).
/// The key of the card on screen, "" when none.
#[derive(Default)]
struct OnScreen(String);

impl OnScreen {
    /// True when this card was not on screen: its time starts now.
    fn show(&mut self, key: &str) -> bool {
        let new = self.0 != key;
        key.clone_into(&mut self.0);
        new
    }

    /// True when the card of this key was on screen; it is not any more.
    fn leave(&mut self, key: &str) -> bool {
        let was = self.0 == key;
        if was {
            self.0.clear();
        }
        was
    }
}

#[derive(Default)]
struct Queue(Vec<(&'static str, String)>);

impl Queue {
    /// The same card again keeps its place.
    fn post(&mut self, from: &'static str, id: &str) {
        if !self.0.iter().any(|c| c.0 == from && c.1 == id) {
            self.0.push((from, id.to_owned()));
        }
    }

    /// Ahead of the others: it is about this minute. A card on screen comes back after it.
    fn post_first(&mut self, from: &'static str, id: &str) {
        self.retract(from, id);
        self.0.insert(0, (from, id.to_owned()));
    }

    fn retract(&mut self, from: &str, id: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|c| !(c.0 == from && c.1 == id));
        self.0.len() != before
    }

    fn take(&mut self, key: &str) -> Option<(&'static str, String)> {
        let at = self.0.iter().position(|c| key_of(c.0, &c.1) == key)?;
        Some(self.0.remove(at))
    }
}

fn key_of(from: &str, id: &str) -> String {
    format!("{from}/{id}")
}

thread_local! {
    static QUEUE: RefCell<Queue> = RefCell::default();
    static SHOWN: RefCell<OnScreen> = RefCell::default();
    static HEIGHT: Cell<f32> = const { Cell::new(0.0) };
    static TUCKED: Cell<bool> = const { Cell::new(false) };
    /// Takes away a card that leaves by itself.
    static LEAVE: Timer = Timer::default();
}

pub fn post(from: &'static str, id: &str) {
    QUEUE.with_borrow_mut(|q| q.post(from, id));
    events::push(Ev::Cards);
}

pub fn post_first(from: &'static str, id: &str) {
    QUEUE.with_borrow_mut(|q| q.post_first(from, id));
    events::push(Ev::Cards);
}

pub fn retract(from: &'static str, id: &str) {
    if QUEUE.with_borrow_mut(|q| q.retract(from, id)) {
        gone(&key_of(from, id));
        events::push(Ev::Cards);
    }
}

/// Tucked to the screen edge, only these show: alarms, a meeting to join, the end of a focus round and the colour
/// that the owner picked (mimi-1.2: alarm notices and priority notices). The others wait.
fn shows(from: &str) -> bool {
    !TUCKED.get() || matches!(from, "alarm" | "meeting" | "focus" | HOST)
}

pub fn set_tucked(on: bool) {
    TUCKED.set(on);
    // A card on screen that now has to wait stays in the queue, and its time does not run while it cannot be seen.
    if let Some(key) = shown()
        && !shows(key.split('/').next().unwrap_or_default())
    {
        gone(&key);
    }
}

pub fn waiting() -> bool {
    QUEUE.with_borrow(|q| q.0.iter().any(|c| shows(c.0)))
}

/// The key of the card on screen.
pub fn shown() -> Option<String> {
    SHOWN.with_borrow(|s| (!s.0.is_empty()).then(|| s.0.clone()))
}

/// The card of this key is taken away: the same one posted again is new, also when no page was filled between.
fn gone(key: &str) {
    if SHOWN.with_borrow_mut(|s| s.leave(key)) {
        HEIGHT.set(0.0);
        LEAVE.with(Timer::stop);
    }
}

/// The body height the card on screen needs, logical px; 0 when none.
pub fn height() -> f32 {
    HEIGHT.get()
}

/// The owner answered the card of this key (None: closed it), or its time ran out.
pub fn answer(key: &str, answer: Option<usize>) {
    let Some((from, id)) = QUEUE.with_borrow_mut(|q| q.take(key)) else { return };
    gone(key);
    events::push(Ev::Cards);
    if let Some(i) = panels::index(from) {
        (PANELS[i].def.answer)(&id, answer);
    }
}

/// Puts the oldest card into the window's global; `hidden`: cards wait (a ring).
pub fn fill(ui: &PanelWindow, ctx: &Ctx, hidden: bool) {
    ui.global::<CardHostData>().set_swatched(false);
    let card = loop {
        let Some((from, id)) = QUEUE.with_borrow(|q| q.0.iter().find(|c| shows(c.0)).cloned()).filter(|_| !hidden) else { break None };
        match panels::index(from).and_then(|i| (PANELS[i].def.card)(ui, ctx, &id)) {
            Some(card) => break Some((key_of(from, &id), card)),
            // Its owner has nothing to say any more.
            None => _ = QUEUE.with_borrow_mut(|q| q.retract(from, &id)),
        }
    };
    let data = ui.global::<CardHostData>();
    data.set_shown(card.is_some());
    let Some((key, card)) = card else {
        HEIGHT.set(0.0);
        SHOWN.with_borrow_mut(|s| s.0.clear());
        LEAVE.with(Timer::stop);
        return;
    };
    // The places are those of card-host.slint: 48 px of text, then the keys, then 12 px.
    let on = |name| panels::index(name).is_some_and(|i| i as i32 == ui.get_page());
    let top = if on("shelf") {
        panels::shelf::card_top(!card.keys.is_empty())
    } else if on("today") && ui.global::<TodayData>().get_hero().editing {
        // The edit line is in the main card: the card goes under it.
        TODAY_EDIT_TOP
    } else {
        TOP
    };
    // The code of the phone link stays free for the camera.
    let narrow = on("shelf") && ui.global::<ShelfData>().get_linked();
    data.set_top(top);
    data.set_left(if narrow { BESIDE_CODE } else { 16.0 });
    HEIGHT.set(top + if card.keys.is_empty() { 60.0 } else { 96.0 } + if narrow { 20.0 } else { 0.0 });
    let more = QUEUE.with_borrow(|q| q.0.iter().filter(|c| shows(c.0)).count()).saturating_sub(1);
    data.set_more(if more > 0 { format!("+{more}") } else { String::new() }.into());
    data.set_id(key.as_str().into());
    data.set_text(card.text.into());
    data.set_keys(ModelRc::new(VecModel::from(card.keys.into_iter().map(SharedString::from).collect::<Vec<_>>())));
    if SHOWN.with_borrow_mut(|s| s.show(&key)) {
        LEAVE.with(|t| match card.secs {
            Some(secs) => t.start(TimerMode::SingleShot, Duration::from_secs(secs.into()), move || answer(&key, None)),
            None => t.stop(),
        });
    }
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Open,
    Close,
    Fill,
}

/// What the island does when the queue changed; `page`: the open page, `host`: the row of "card-host".
/// While an alarm rings, cards wait: no page opens or closes for them.
pub fn step(waiting: bool, ringing: bool, page: Option<usize>, host: usize) -> Step {
    match page {
        _ if ringing => Step::Fill,
        None if waiting => Step::Open,
        Some(p) if p == host && !waiting => Step::Close,
        _ => Step::Fill,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_queue_oldest_first_and_an_update_keeps_its_place() {
        let mut q = Queue::default();
        q.post("alarm", "missed:a");
        q.post("alarm", "missed:b");
        q.post("today", "missed:a");
        q.post("alarm", "missed:a");
        assert_eq!(q.0.len(), 3);
        assert_eq!(q.0[0].1, "missed:a");
        assert!(q.retract("alarm", "missed:a") && !q.retract("alarm", "missed:a"));
        assert_eq!(q.take("today/missed:a").map(|c| c.0), Some("today"));
        assert!(q.take("today/missed:a").is_none(), "a second click on a card that left answers nothing");
        assert_eq!(q.0, [("alarm", "missed:b".to_owned())]);
    }

    #[test]
    fn a_card_opens_over_a_closed_mimi_and_stays_over_an_open_panel() {
        assert_eq!(step(true, false, None, 1), Step::Open);
        assert_eq!(step(true, false, Some(2), 1), Step::Fill, "the panel stays under the card");
        assert_eq!(step(false, false, Some(1), 1), Step::Close);
        assert_eq!(step(false, false, Some(2), 1), Step::Fill);
        assert_eq!(step(false, false, None, 1), Step::Fill);
        assert_eq!(step(true, true, None, 1), Step::Fill, "cards wait while it rings");
        assert_eq!(step(false, true, Some(1), 1), Step::Fill, "the ring takes the card page, it does not close");
    }

    #[test]
    fn a_tucked_mimi_shows_only_the_cards_that_cannot_wait() {
        set_tucked(true);
        for from in ["alarm", "meeting", "focus", HOST] {
            assert!(shows(from), "{from}");
        }
        assert!(!shows("today") && !shows("settings") && !shows("convert"));
        set_tucked(false);
        assert!(shows("today") && shows("settings"));
    }

    #[test]
    fn a_card_that_left_and_comes_again_starts_its_time_again() {
        let mut on = OnScreen::default();
        assert!(on.show("alarm/unsaved"));
        assert!(!on.show("alarm/unsaved"), "an update keeps the running time");
        assert!(!on.leave("alarm/soon:a"));
        assert!(on.leave("alarm/unsaved"));
        assert!(on.show("alarm/unsaved"));
    }
}
