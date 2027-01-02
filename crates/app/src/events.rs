//! One queue on the UI thread. Window procedures, Slint callbacks and the core only add to it;
//! `Island::step` is the one reader. So no handler runs app code inside another handler.

use crate::panels::Job;
use std::cell::RefCell;

#[derive(Debug, PartialEq)]
pub enum Ev {
    /// The mouse moved somewhere (raw input).
    Mouse,
    /// A mouse button went down somewhere, at this screen point.
    ButtonDown(i32, i32),
    /// Test message: the cursor is at this screen point.
    TestCursor(i32, i32),
    /// A click on the closed pet, at this point of its click window (px).
    PetClick(i32, i32),
    /// One turn of the wheel over the closed pet; true: away from the owner (louder).
    Wheel(bool),
    /// A Windows setting changed (animations may be off now).
    SystemChanged,
    /// Display or scale change.
    Relayout,
    Quit,
    /// One composed frame passed (the frame clock).
    Tick,
    /// The level bars take their next step (20 a second while a song shows).
    Level,
    /// The panel window is on screen with its first frame.
    PanelDrawn,
    Back,
    /// The system asks the panel window to close (Alt+F4).
    Dismiss,
    /// Show the panel of this name.
    Open(String),
    /// Open it by itself: only when Mimi is closed or shows Home.
    Show(&'static str),
    /// The queue of cards changed (notice.rs).
    Cards,
    /// A drag from the closed pet up to the screen edge: tuck.
    TuckDrag,
    /// The same in the panel window, from this height (logical px).
    PanelDragUp(f64),
    /// The tucked line was pulled down.
    Untuck,
    /// The cursor came onto the tucked line or left it.
    Hover(bool),
    /// The pointer has rested on closed Mimi.
    HoverRest,
    /// The pointer has been off a panel that came by hover.
    HoverAway,
    /// Esc in the panel; true: a text field has the focus.
    Esc(bool),
    EmptyClick,
    FaceClick,
    /// A control of the panel got the press.
    ControlPress,
    /// The language choice: 0 auto, 1 EN, 2 RU, 3 AZ.
    Lang(i32),
    /// An event of the core: its name and payload.
    Core(String, serde_json::Value),
    /// From the tray, a hotkey, the full-screen watch or the window glance (host.rs).
    Host(crate::host::Sig),
    /// Work of a panel's own callback.
    Job(Job),
    /// Take this colour (a row of `theme::THEMES`).
    Theme(usize),
    /// Test: write a picture of the app's own pixels, with this number.
    Dump(u32),
    /// Test: write a picture of every frame of the next size move.
    DumpMove(u32),
}

thread_local!(static QUEUE: RefCell<Vec<Ev>> = const { RefCell::new(Vec::new()) });

pub fn push(ev: Ev) {
    QUEUE.with_borrow_mut(|q| {
        // A 1000 Hz mouse needs one look at the cursor per turn, not one per report.
        if !(ev == Ev::Mouse && q.last() == Some(&Ev::Mouse)) {
            q.push(ev);
        }
    });
}

pub fn take() -> Vec<Ev> {
    QUEUE.take()
}
