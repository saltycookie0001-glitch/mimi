//! Tests of alarm.rs: the heights, the clock text, the day circles.

use super::*;
use slint::PlatformError;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};

fn alarm(at: i64, off: bool) -> Alarm {
    Alarm { id: at.to_string(), at, off, ..Default::default() }
}

#[test]
fn the_list_grows_with_its_rows_and_folds_after_two() {
    let many: Vec<Alarm> = (1..=6).map(|i| alarm(i * 1000, false)).collect();
    assert_eq!(list_height(&[], false, 0), 150.0);
    assert_eq!(list_height(&many[..1], false, 0), 182.0);
    assert_eq!(list_height(&many[..3], false, 0), 262.0);
    assert_eq!(list_height(&many, false, 0), 262.0, "two rows; More shares the New alarm line");
    assert_eq!(list_height(&many, true, 1), 338.0, "three rows, More and a warning");
    assert_eq!(rows_shown(&many, true), (5, 3));
    // All switched off: no next card, the rows start at the top.
    assert_eq!(list_height(&[alarm(1, true)], false, 0), 150.0);
    let tallest = height_of(&State { expanded: true, ..Default::default() }, View::List, &many);
    assert_eq!(tallest, 338.0, "three rows, the New alarm line and the calendar line");
    assert!(tallest <= super::super::PANELS[super::super::index(NAME).unwrap()].h, "the tallest fits its row");
    assert_eq!(height_of(&State::default(), View::Ring, &many), 232.0, "the ring has no section row");
}

/// Slint keeps its platform per thread, so this test has its own.
struct Headless(Rc<MinimalSoftwareWindow>);

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

#[test]
fn the_section_row_leaves_with_the_list_so_her_face_rings_in_the_middle() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless(window))).unwrap();
    let ui = PanelWindow::new().unwrap();
    ui.set_page(super::super::index(NAME).unwrap() as i32);
    let data = ui.global::<AlarmData>();
    // The list is open, then the form or a ring takes its place.
    for (view, row) in [(View::List, true), (View::Ring, false), (View::List, true), (View::Edit, false)] {
        data.set_view(view as i32);
        assert_eq!(ui.get_seat().w > 0.0, row, "{view:?}");
    }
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

#[test]
fn the_card_on_more_shows_the_clock_and_the_day_of_the_next_alarm() {
    use chrono::TimeZone;
    let w = alarm_text::tests::words();
    let now = Local.with_ymd_and_hms(2027, 1, 1, 12, 0, 0).unwrap();
    let next = alarm(Local.with_ymd_and_hms(2027, 1, 2, 7, 30, 0).unwrap().timestamp_millis(), false);
    let lines = card_lines(&next, ("7:30".into(), String::new()), now, &w);
    assert_eq!(lines, ("Tomorrow · 7:30".into(), "Tomorrow".into(), "7:30".into()));
    let lines = card_lines(&next, ("7:30".into(), "AM".into()), now, &w);
    assert_eq!(lines, ("Tomorrow · 7:30 AM".into(), "Tomorrow · AM".into(), "7:30".into()));
}
