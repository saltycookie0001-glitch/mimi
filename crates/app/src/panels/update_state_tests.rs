use super::*;

fn offered() -> State {
    let mut s = State::default();
    s.found(Some("1.4.0".into()));
    s
}

const FREE: Busy = Busy { ring: false, focus: false, typed: false, convert: false, phone: false, unsaved: false };

#[test]
fn one_tap_downloads_saves_and_starts() {
    let mut s = offered();
    assert_eq!((s.mark(), View::of(&s).keys), (1, &[Key::Install][..]));
    assert_eq!(s.tap(), Some(Step::Download));
    assert_eq!(s.tap(), None, "a second tap");
    s.percent(62);
    assert_eq!((s.mark(), View::of(&s).sign), (2, Sign::Percent(62)));
    s.percent(-1);
    assert_eq!(View::of(&s).sign, Sign::Arrow);
    assert_eq!(s.downloaded(Ok(())), Some(Step::Guard));
    assert_eq!(s.guard(FREE), Some(Step::Save));
    assert_eq!(s.stage, Stage::Saving);
    assert_eq!(s.tap(), None);
    assert_eq!(s.saved(true, FREE), Some(Step::Launch));
    assert_eq!(s.launched(Ok(())), Some(Step::Quit));
}

#[test]
fn nothing_starts_without_a_tap() {
    let mut s = offered();
    s.found(Some("1.5.0".into()));
    s.percent(10);
    assert_eq!((s.downloaded(Ok(())), s.guard(FREE), s.saved(true, FREE), s.launched(Ok(()))), (None, None, None, None));
    assert_eq!((s.stage.clone(), s.offer.as_deref(), s.ready), (Stage::Idle, Some("1.5.0"), false));
}

#[test]
fn something_in_the_way_holds_the_checked_file_until_the_owner_taps_again() {
    for busy in [Busy { ring: true, ..FREE }, Busy { focus: true, ..FREE }, Busy { typed: true, ..FREE }, Busy { convert: true, ..FREE }, Busy { phone: true, ..FREE }, Busy { unsaved: true, ..FREE }]
    {
        let mut s = offered();
        s.tap();
        s.downloaded(Ok(()));
        assert_eq!(s.guard(busy), None, "{busy:?}");
        assert!(matches!(s.stage, Stage::Waiting(Some(_))), "{busy:?}");
        assert!(!s.look(busy));
        assert!(s.look(FREE), "it says once that it is free");
        assert!(!s.look(FREE));
        assert_eq!(s.stage, Stage::Waiting(None), "it does not start by itself");
        assert_eq!(s.tap(), Some(Step::Guard), "no second download");
        assert_eq!(s.guard(FREE), Some(Step::Save));
    }
}

#[test]
fn a_ring_that_starts_during_the_saves_stops_the_launch() {
    let mut s = offered();
    s.tap();
    s.downloaded(Ok(()));
    s.guard(FREE);
    assert_eq!(s.saved(true, Busy { ring: true, ..FREE }), None);
    assert_eq!(s.stage, Stage::Waiting(Some(Block::Ring)));
}

#[test]
fn a_failed_save_stops_the_launch_and_try_again_keeps_the_file() {
    let mut s = offered();
    s.tap();
    s.downloaded(Ok(()));
    s.guard(FREE);
    assert_eq!(s.saved(false, FREE), None);
    assert_eq!((s.stage.clone(), s.mark()), (Stage::Failed(Fault::Save), 3));
    assert_eq!(s.tap(), Some(Step::Guard));
}

#[test]
fn a_failed_download_or_start_downloads_again_on_try_again() {
    let mut s = offered();
    s.tap();
    s.downloaded(Err(Fault::of("signature")));
    assert_eq!((s.stage.clone(), View::of(&s).red, View::of(&s).keys), (Stage::Failed(Fault::Signature), true, &[Key::Retry, Key::Download][..]));
    assert_eq!(s.tap(), Some(Step::Download));
    s.downloaded(Ok(()));
    s.guard(FREE);
    s.saved(true, FREE);
    assert_eq!(s.launched(Err(Fault::of("installer"))), None);
    assert_eq!(s.tap(), Some(Step::Download));
}

#[test]
fn a_check_ends_in_an_offer_nothing_newer_or_a_fault() {
    let mut s = State::default();
    assert_eq!(View::of(&s).keys, &[Key::Check]);
    assert_eq!(s.check(), Some(Step::Check));
    assert_eq!(s.check(), None);
    s.checked(Ok(None));
    assert_eq!((s.stage.clone(), s.mark()), (Stage::Latest, 0));
    s.check();
    s.checked(Err(Fault::Network));
    assert_eq!(s.stage, Stage::NoAnswer(Fault::Offline));
    assert_eq!(s.tap(), Some(Step::Check), "Try again asks again");
    s.checked(Ok(Some("1.4.0".into())));
    assert_eq!((s.stage.clone(), s.mark()), (Stage::Idle, 1));
}

#[test]
fn a_gone_update_takes_its_mark_and_failure_away_but_not_a_running_download() {
    let mut s = offered();
    s.tap();
    s.found(None);
    assert_eq!(s.offer.as_deref(), Some("1.4.0"));
    s.downloaded(Err(Fault::Network));
    s.found(None);
    assert_eq!((s.stage.clone(), s.offer.clone(), s.mark()), (Stage::Idle, None, 0));
}

/// Waiting with a checked 1.4.0, or after a save that failed.
fn held(save_failed: bool) -> State {
    let mut s = offered();
    s.tap();
    s.downloaded(Ok(()));
    if save_failed {
        s.guard(FREE);
        s.saved(false, FREE);
    } else {
        s.guard(Busy { focus: true, ..FREE });
    }
    s
}

#[test]
fn a_newer_or_a_gone_version_takes_the_saved_file_out_of_use() {
    for save_failed in [false, true] {
        let mut s = held(save_failed);
        s.found(Some("1.4.0".into()));
        assert!(s.ready, "the same version keeps it");
        s.found(Some("1.5.0".into()));
        assert_eq!((s.stage.clone(), s.offer.as_deref(), s.ready), (Stage::Idle, Some("1.5.0"), false));
        assert_eq!(s.tap(), Some(Step::Download), "not the old file");

        let mut s = held(save_failed);
        s.found(None);
        assert_eq!((s.stage.clone(), s.offer.clone(), s.ready), (Stage::Idle, None, false));
    }
    // A check by hand after a failed save says the same.
    for found in [Some("1.5.0".to_owned()), None] {
        let mut s = held(true);
        assert_eq!(s.check(), Some(Step::Check));
        s.checked(Ok(found.clone()));
        assert!(!s.ready, "{found:?}");
    }
}

#[test]
fn the_news_of_an_update_never_takes_a_running_download_off_the_panel() {
    let mut s = State::default();
    assert!(s.news());
    assert_eq!(s.stage, Stage::Done);
    let mut s = offered();
    s.tap();
    assert!(!s.news());
    assert_eq!(s.downloaded(Ok(())), Some(Step::Guard));
}

#[test]
fn a_pulled_release_takes_the_offer_away() {
    let mut s = offered();
    s.tap();
    assert_eq!(s.downloaded(Err(Fault::of("none"))), None);
    assert_eq!((s.stage.clone(), s.offer.clone(), s.mark()), (Stage::Latest, None, 0));
}

#[test]
fn a_check_without_a_line_does_not_speak_of_a_download() {
    let mut s = State::default();
    s.check();
    s.checked(Err(Fault::Network));
    assert_eq!(s.stage, Stage::NoAnswer(Fault::Offline));
    let mut s = offered();
    s.tap();
    s.downloaded(Err(Fault::Network));
    assert_eq!(s.stage, Stage::Failed(Fault::Network));
}

#[test]
fn a_new_version_replaces_news_that_nobody_closed() {
    let mut s = State::default();
    assert!(s.news());
    s.found(Some("1.5.0".into()));
    assert_eq!((s.stage.clone(), s.offer.as_deref()), (Stage::Idle, Some("1.5.0")));
}
