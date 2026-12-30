use super::*;

/// A Kiln with 9 sessions whose pieces are seen (no core: nothing is read or written here).
fn open_kiln() -> State {
    let mut s = State::new();
    s.grow.sessions = 9;
    s.grow.seen = s.table.iter().map(|p| p.id.clone()).collect();
    s.on = true;
    s
}

#[test]
fn back_goes_from_the_mirror_to_the_pieces_to_the_kiln() {
    let mut s = open_kiln();
    (s.view, s.sel) = (MIRROR, -1);
    assert!(s.step_back());
    assert_eq!((s.view, s.sel), (PIECES, 0));
    assert!(s.step_back());
    assert_eq!(s.view, KILN);
    assert!(!s.step_back(), "then the panel itself goes back");
}

#[test]
fn a_locked_tile_only_says_when_it_fires() {
    let mut s = open_kiln();
    s.view = MIRROR;
    assert!(s.act("wear", 7).is_empty());
    assert_eq!((s.pick, s.grow.mood.as_deref()), (Some(7), None));
}

#[test]
fn keys_with_a_wrong_index_do_nothing() {
    let mut s = open_kiln();
    for i in [-1, 8, 99] {
        s.act("shelf", i);
        s.act("tryon", i);
        s.act("wear", i);
    }
    assert_eq!((s.view, s.pick), (KILN, None));
}

#[test]
fn the_newest_unseen_piece_plays_and_a_slot_tap_ends_it() {
    let mut s = open_kiln();
    s.grow.seen.truncate(1);
    assert!(s.reward_now(Duration::ZERO).is_empty());
    assert_eq!((s.reward.piece.as_deref(), s.reward.going, s.fresh.len()), (Some("teapot"), true, 4));
    let seen = s.act("shelf", 2);
    assert_eq!((seen.len(), s.view, s.sel, s.reward.piece.clone()), (4, PIECES, 2, None));
}

#[test]
fn with_reduced_motion_the_reward_is_seen_at_once_and_skip_adds_nothing() {
    let mut s = open_kiln();
    s.grow.seen.truncate(3);
    s.calm = true;
    assert_eq!(s.reward_now(Duration::ZERO).len(), 2);
    assert!(!s.reward.going && s.reward.piece.is_some());
    assert!(s.act("skip", 0).is_empty());
    s.act("again", 0);
    assert!(!s.reward.going, "no motion on Again either");
}

#[test]
fn a_scene_that_had_not_begun_is_not_seen() {
    let mut s = open_kiln();
    s.grow.seen.truncate(1);
    assert!(s.reward_now(OPENING).is_empty());
    assert!(s.leave_panel(false).is_empty(), "closed while the panel was opening");
    s.on = true;
    s.reward_now(Duration::ZERO);
    assert_eq!(s.leave_panel(false).len(), 4, "a scene that ran is seen");
}

#[test]
fn t_runs_from_0_to_1() {
    let mut s = open_kiln();
    assert_eq!(s.t(), 1.0);
    s.since = Some(Instant::now() + OPENING);
    assert_eq!(s.t(), 0.0, "held while the panel opens");
}
