//! Tests of alarm.rs: the heights, the clock text, the day circles.

use super::*;

fn alarm(at: i64, off: bool) -> Alarm {
    Alarm { id: at.to_string(), at, off, ..Default::default() }
}

#[test]
fn the_list_grows_with_its_rows_and_folds_after_two() {
    let many: Vec<Alarm> = (1..=6).map(|i| alarm(i * 1000, false)).collect();
    assert_eq!(list_height(&[], false, 0), 148.0);
    assert_eq!(list_height(&many[..1], false, 0), 152.0);
    assert_eq!(list_height(&many[..3], false, 0), 248.0);
    assert_eq!(list_height(&many, false, 0), 280.0, "two rows and More");
    assert_eq!(list_height(&many, true, 1), 364.0, "three rows, More and a warning");
    assert_eq!(rows_shown(&many, true), (5, 3));
    // All switched off: no next card, the rows start at the top.
    assert_eq!(list_height(&[alarm(1, true)], false, 0), 116.0);
    assert!(list_height(&many, true, 1) <= super::super::PANELS[super::super::index(NAME).unwrap()].h, "the tallest fits its row");
}

#[test]
fn am_pm_is_split_from_the_digits() {
    assert_eq!(split_clock("3:25 PM"), ("3:25".into(), "PM".into()));
    assert_eq!(split_clock("15:25"), ("15:25".into(), String::new()));
    assert_eq!(split_clock("PM 3:25"), ("3:25".into(), "PM".into()));
}

#[test]
fn day_circles() {
    assert_eq!((chip("Mon", 1), chip("пн", 2), chip("B.e", 3)), ("M".into(), "Пн".into(), "B.e".into()));
}

#[test]
fn a_long_name_leaves_room_for_the_time_and_only_a_missed_card_stays() {
    assert_eq!(short("Gym"), "Gym");
    let long = short(&"abc ".repeat(20));
    assert!(long.chars().count() <= 30 && long.ends_with('…'), "{long}");
    assert_eq!(secs(&Kind::Missed), None);
    assert_eq!(secs(&Kind::Damaged), None);
    assert!(secs(&Kind::Soon).is_some() && secs(&Kind::Stopped).is_some());
}

#[test]
fn an_old_stopped_card_is_dropped_and_a_missed_one_is_not() {
    assert!(!stale(&Kind::Stopped, 9_000) && stale(&Kind::Stopped, 11_000) && stale(&Kind::Snoozed, 11_000));
    assert!(!stale(&Kind::Missed, 3_600_000));
}

#[test]
fn a_save_problem_is_said_once_and_each_store_has_its_own_card() {
    let mut failing = Vec::new();
    assert_eq!(alarm_actions::save_card(&mut failing, "alarm-save", false), Some(true));
    assert_eq!(alarm_actions::save_card(&mut failing, "alarm-save", false), None, "a change that fails again is not a new problem");
    assert_eq!(alarm_actions::save_card(&mut failing, "shelf-save", false), Some(true), "another store is");
    assert_eq!(alarm_actions::save_card(&mut failing, "alarm-save", true), Some(false), "its card goes, the shelf's stays");
    assert_eq!(alarm_actions::save_card(&mut failing, "alarm-save", false), Some(true), "a new problem");
    // The other stores have the same words, so they share one card.
    assert_eq!(alarm_actions::save_card(&mut failing, "focus-save", false), Some(true));
    assert_eq!(alarm_actions::save_card(&mut failing, "grow-save", false), Some(true), "a new problem: the shared card shows");
    assert_eq!(alarm_actions::save_card(&mut failing, "grow-save", false), None, "but only once");
    assert_eq!(alarm_actions::save_card(&mut failing, "focus-save", true), None, "the Kiln still cannot save");
    assert_eq!(alarm_actions::save_card(&mut failing, "grow-save", true), Some(false));
}

#[test]
fn one_store_that_saves_again_does_not_hide_another_that_cannot() {
    let mut failing = Vec::new();
    assert!(alarm_actions::note_save(&mut failing, "focus-save", false));
    assert!(alarm_actions::note_save(&mut failing, "stats-save", false));
    assert!(alarm_actions::note_save(&mut failing, "focus-save", true));
    assert!(!alarm_actions::note_save(&mut failing, "stats-save", true));
}

#[test]
fn the_clock_has_a_two_digit_hour() {
    let two = |s: &str| two_digit_hour(s.into());
    assert_eq!([two("0:00"), two("3:25"), two("23:59"), two("12:00")], ["00:00", "03:25", "23:59", "12:00"]);
    // Russian and Azerbaijani always 24 h, two digits.
    assert_eq!(clock(0, 1).0.len(), 5);
}
