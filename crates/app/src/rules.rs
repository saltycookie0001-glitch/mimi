//! What a click on an empty part and Esc do (mimi-1.2: gesture.ts, close-rule.ts, esc-rule.ts). Pure.

/// A click that closes Mimi is quick; a long press is not a click (gesture.ts CLOSE_MAX_MS).
pub const CLOSE_MAX_SECS: f64 = 0.7;
const BTN_SETTLE_SECS: f64 = 0.7;
const SAME_SPOT_PX: f64 = 24.0;
const DOUBLE_CLICK_SECS: f64 = 0.3;

/// A press on a control: when, where (logical px in the panel) and which view it saw.
#[derive(Clone, Copy)]
pub struct Press<V> {
    pub at: f64,
    pub pos: (f64, f64),
    pub view: V,
}

/// A button can change the panel; the second click of a double click then lands on empty space and must not close
/// Mimi (close-rule.ts holdClose).
pub fn hold_close<V: PartialEq>(button: Option<&Press<V>>, click: &Press<V>) -> bool {
    button.is_some_and(|b| {
        let since = click.at - b.at;
        (0.0..=BTN_SETTLE_SECS).contains(&since) && (b.view != click.view || (click.pos.0 - b.pos.0).hypot(click.pos.1 - b.pos.1) < SAME_SPOT_PX)
    })
}

/// The second click of a double click: it must not turn round what the first one began.
pub fn double<V>(first: Option<&Press<V>>, click: &Press<V>) -> bool {
    first.is_some_and(|f| (0.0..=DOUBLE_CLICK_SECS).contains(&(click.at - f.at)) && (click.pos.0 - f.pos.0).hypot(click.pos.1 - f.pos.1) < SAME_SPOT_PX)
}

/// A click outside an open panel closes it, unless the panel is a card that waits for an answer, the owner picks a
/// file for the shelf, or the panel holds typed input or running work (Def::hold).
pub fn outside_click_closes(card_host: bool, picking: bool, held: bool, ours: bool) -> bool {
    !(card_host || picking || held || ours)
}

/// What happens to the page that another one takes the place of.
#[derive(PartialEq, Debug)]
pub enum Leave {
    /// It ends as usual.
    Close,
    /// A ring takes its place while it holds: it is set aside as it is, with what was typed, until the ring is over.
    Park,
    /// The owner went elsewhere: the page that was set aside ends too.
    CloseBoth,
}

/// `parked`: the page set aside already. The ring and its cards come and go over it; only going back keeps it.
pub fn leave(old_holds: bool, new: usize, new_pinned: bool, new_is_cards: bool, parked: Option<usize>) -> Leave {
    match parked {
        None if old_holds && new_pinned => Leave::Park,
        Some(page) if page != new && !new_pinned && !new_is_cards => Leave::CloseBoth,
        _ => Leave::Close,
    }
}

/// A hotkey or the tray asks for a panel: true when the open one stays and only comes to the front.
pub fn keeps_held(holds: bool, parked: bool) -> bool {
    holds || parked
}

/// The drag that tucks Mimi to the screen edge (mimi-1.2 tuck-rule.ts), logical px: up from the press, ...
const TUCK_RISE: f64 = 24.0;
/// ... let go this near the top edge ...
const TUCK_EDGE: f64 = 4.0;
/// ... and not before this: a shorter press is a click or a glitch.
const TUCK_MIN_SECS: f64 = 0.04;
/// A tucked Mimi comes back when the line is pulled down more than this.
const PULL: f64 = 12.0;

/// Decided once, at the release. `press_y` and `y` count from the top edge of the screen.
pub fn tucks(press_y: f64, y: f64, held: f64) -> bool {
    held >= TUCK_MIN_SECS && press_y - y >= TUCK_RISE && y <= TUCK_EDGE
}

pub fn pulls(down: f64) -> bool {
    down > PULL
}

#[derive(PartialEq, Debug)]
pub enum Esc {
    /// Leave the text field only.
    Blur,
    Back,
    Close,
}

/// esc-rule.ts for a panel with a Back key; Home has none, so Esc closes it.
pub fn esc(in_field: bool, has_back: bool) -> Esc {
    match (has_back, in_field) {
        (true, true) => Esc::Blur,
        (true, false) => Esc::Back,
        (false, _) => Esc::Close,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(at: f64, x: f64, view: u8) -> Press<u8> {
        Press { at, pos: (x, 10.0), view }
    }

    #[test]
    fn a_ring_sets_a_held_page_aside_and_gives_it_back() {
        let (held, ring, cards, home) = (3, 1, 7, 0);
        assert_eq!(leave(true, ring, true, false, None), Leave::Park);
        assert_eq!(leave(false, cards, false, true, Some(held)), Leave::Close, "the Stop card");
        assert_eq!(leave(false, held, false, false, Some(held)), Leave::Close, "back to what was held");
        assert_eq!(leave(false, home, false, false, Some(held)), Leave::CloseBoth, "the owner went elsewhere");
        assert_eq!(leave(false, ring, true, false, None), Leave::Close, "a page with nothing to lose");
        assert_eq!(leave(true, home, false, false, None), Leave::Close, "the owner's own navigation");
    }

    #[test]
    fn a_hotkey_or_the_tray_does_not_replace_a_held_page() {
        assert!(keeps_held(true, false) && keeps_held(false, true));
        assert!(!keeps_held(false, false));
    }

    #[test]
    fn a_click_outside_does_not_close_a_panel_that_holds() {
        assert!(outside_click_closes(false, false, false, false));
        assert!(!outside_click_closes(false, false, true, false), "typed input or a save that runs");
        assert!(!outside_click_closes(true, false, false, false));
        assert!(!outside_click_closes(false, true, false, false));
        assert!(!outside_click_closes(false, false, false, true));
    }

    #[test]
    fn a_second_click_after_a_button_that_changed_the_panel_is_held_back() {
        let b = press(1.0, 0.0, 0);
        assert!(hold_close(Some(&b), &press(1.3, 200.0, 1)));
        assert!(hold_close(Some(&b), &press(1.3, 10.0, 0)));
        assert!(!hold_close(Some(&b), &press(1.3, 200.0, 0)));
        assert!(!hold_close(Some(&b), &press(1.8, 10.0, 1)));
        assert!(!hold_close(None, &press(1.3, 10.0, 0)));
    }

    #[test]
    fn only_a_quick_click_on_the_same_spot_is_a_double_click() {
        let first = press(1.0, 0.0, 0);
        assert!(double(Some(&first), &press(1.2, 10.0, 1)));
        assert!(!double(Some(&first), &press(1.2, 60.0, 0)));
        assert!(!double(Some(&first), &press(1.4, 0.0, 0)));
        assert!(!double(None, &press(1.2, 0.0, 0)));
    }

    // tuck-rule.test.ts of mimi-1.2.
    #[test]
    fn only_a_deliberate_drag_to_the_top_edge_tucks() {
        for (press, up) in [(2.0, 2.0), (8.0, 5.0), (6.0, 3.0), (14.0, 2.0), (25.0, 2.0), (40.0, 20.0), (2.0, 40.0)] {
            assert!(!tucks(press, up, 0.2), "{press} -> {up}");
        }
        assert!(tucks(40.0, 2.0, 0.2) && tucks(28.0, 4.0, 0.2) && tucks(38.0, -1.0, 0.2));
        assert!(!tucks(38.0, 2.0, 0.039), "a glitch");
        for y in 0..=40 {
            for j in -3..=3 {
                let y = f64::from(y);
                assert!(!tucks(y, (y + f64::from(j)).max(0.0), 0.12));
            }
        }
        assert!(pulls(12.5) && !pulls(12.0) && !pulls(-30.0));
    }

    #[test]
    fn esc_leaves_a_field_first() {
        assert_eq!(esc(true, true), Esc::Blur);
        assert_eq!(esc(false, true), Esc::Back);
        assert_eq!(esc(false, false), Esc::Close);
    }
}
