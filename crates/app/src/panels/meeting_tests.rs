use super::rules::{self, Ago, When};
use super::*;
use chrono::{Local, NaiveDate, TimeZone};

fn at(h: u32, m: u32) -> chrono::DateTime<Local> {
    Local.with_ymd_and_hms(2026, 9, 17, h, m, 0).unwrap()
}

#[test]
fn a_new_event_is_30_minutes_ahead_on_a_5_minute_mark() {
    assert_eq!(When::default_at(at(10, 2)), When { day: 0, mins: 10 * 60 + 35 });
    assert_eq!(When::default_at(at(23, 40)), When { day: 1, mins: 10 });
}

#[test]
fn steps_roll_over_and_stay_in_range() {
    let w = When { day: 0, mins: 1435 };
    assert_eq!(w.bump(2, 1), When { day: 1, mins: 0 });
    assert_eq!(When { day: 0, mins: 0 }.bump(1, -1), When { day: 0, mins: 0 }, "not before today");
    assert_eq!(When { day: 1, mins: 30 }.bump(1, -1), When { day: 0, mins: 1410 });
    assert_eq!(When { day: 90, mins: 1430 }.bump(1, 1), When { day: 90, mins: 1439 });
    assert_eq!(w.bump(0, -1).day, 0);
    assert_eq!(When { day: 90, mins: 0 }.bump(0, 1).day, 90);
    let today = NaiveDate::from_ymd_opt(2026, 9, 17).unwrap();
    assert_eq!(When { day: 1, mins: 600 }.start_ms(today), Local.with_ymd_and_hms(2026, 9, 18, 10, 0, 0).unwrap().timestamp_millis());
}

#[test]
fn days_plurals_and_ages() {
    let today = NaiveDate::from_ymd_opt(2026, 9, 17).unwrap();
    let week = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
    let day = |n: u32| rules::day_text(NaiveDate::from_ymd_opt(2026, 9, n).unwrap(), today, ("Today", "Tomorrow", &week));
    assert_eq!([day(17), day(18), day(19)], ["Today", "Tomorrow", "Sa 19"]);
    assert_eq!([1, 2, 5, 11, 21, 24].map(|n| rules::plural(1, n)), [0, 1, 2, 2, 0, 1]);
    assert_eq!([1, 2].map(|n| rules::plural(0, n)), [0, 3]);
    assert_eq!([rules::ago(0, 5), rules::ago(1, 30_000), rules::ago(1, 120_001)], [Ago::Never, Ago::Now, Ago::Min(2)]);
    assert_eq!(rules::ago(1, 7_200_001), Ago::Hour(2));
}

#[test]
fn the_google_switch_needs_a_login_and_keeps_the_saved_choice() {
    assert_eq!(rules::gc_view("on", None, true, None), (true, true), "a new alarm takes the last choice");
    assert_eq!(rules::gc_view("on", Some(false), true, None), (false, true));
    assert_eq!(rules::gc_view("on", Some(false), false, Some(true)), (true, true));
    assert_eq!(rules::gc_view("off", None, true, Some(true)), (false, false));
    assert_eq!(rules::gc_view("expired", Some(true), false, None), (true, false));
    assert!(rules::needs_sync(true, true, false) && rules::needs_sync(true, false, true));
    assert!(!rules::needs_sync(true, false, false) && !rules::needs_sync(false, true, true));
}

#[test]
fn text_rules() {
    assert_eq!(rules::short("  a \n b ", 30), "a b");
    assert_eq!(rules::short(&"x".repeat(40), 30).chars().count(), 30);
    assert!(rules::looks_pasted(0, "https://example.com/basic.ics"));
    assert!(!rules::looks_pasted(27, "https://example.com/basic.ics"), "typing");
    assert!(!rules::looks_pasted(0, "hello, this is not a link"));
}

#[test]
fn a_sentence_of_the_core_finds_its_translation() {
    fn i(t: &str) -> Option<(&'static str, &str)> {
        rules::find_error(t).map(|f| (rules::ERRORS[f.0], f.1))
    }
    assert_eq!(i("Could not reach Google."), Some(("Could not reach Google.", "")));
    assert_eq!(i("Google Calendar refused the event (403 rateLimitExceeded)."), Some(("Google Calendar refused the event ({x}).", "403 rateLimitExceeded")));
    assert_eq!(i("something with https://secret.example/token"), None, "unknown text is never shown");
    assert!(rules::find_error(mimi_core::calendar::link::LinkError::PublicGoogle.message()).is_some());
}

#[test]
fn heights_fit_the_window() {
    let most = crate::panels::PANELS[crate::panels::index(NAME).unwrap()].h;
    assert_eq!(rules::list_height(0, true, false), 140.0);
    assert_eq!(rules::list_height(9, true, true), 284.0);
    assert!(rules::list_height(0, false, true) <= most && 320.0 <= most);
}

/// The Rust names and the Slint arrays are two lists: they must stay in step.
#[test]
fn the_word_lists_match() {
    let slint = include_str!("../../ui/panels/meeting-data.slint");
    let list = |name: &str| {
        let body = slint.split_once(&format!("out property <[string]> {name}: [")).unwrap().1.split_once("];").unwrap().0;
        body.split(',').map(str::trim).filter(|w| !w.is_empty()).map(|w| w.trim_start_matches("MeetingWords.").to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(list("words"), words::NAMES);
    assert_eq!(list("errors"), (0..rules::ERRORS.len()).map(|i| format!("err{i}")).collect::<Vec<_>>());
}

#[test]
fn tests_get_the_made_up_service_and_a_real_request_fails_them() {
    assert!(io::scene().is_some());
    assert!(std::panic::catch_unwind(io::real_only).is_err());
}

/// Calls that reach Google, a calendar server, the browser or the logins live in meeting_io.rs only.
#[test]
fn only_one_file_reaches_the_outside() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut left = vec![src];
    let needles = ["calendar::watch::", "gcal::gcal_", "calendar::spawn(", "gsync::alarm_gsync", "meeting::meeting_join", "gcal::state("];
    while let Some(path) = left.pop() {
        if path.is_dir() {
            left.extend(std::fs::read_dir(path).unwrap().map(|e| e.unwrap().path()));
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        // The shelf copies its own items; this file is the list above.
        if name == "meeting_io.rs" || name == "meeting_tests.rs" || name.starts_with("shelf") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for n in needles {
            assert!(!text.contains(n), "{name} calls {n}");
        }
    }
}

#[test]
fn the_full_scene_has_long_rows_and_one_link_that_gets_no_join_key() {
    assert_eq!(fake::first("full", 0).calendars.len(), 8);
    assert_eq!(fake::first("off", 0).google, "off");
    let links: Vec<&str> = fake::meetings("full").iter().map(|m| m.2).filter(|l| !l.is_empty()).collect();
    assert_eq!(links.iter().filter(|l| !mimi_core::meeting::allowed(l)).count(), 1);
}

#[test]
fn back_walks_the_views_and_stays_in_the_panel() {
    STATE.with_borrow_mut(|s| (s.view, s.ret) = (View::Pick, Some("list")));
    assert!(back(), "the list asked for the services");
    assert_eq!(STATE.with_borrow(|s| s.view), View::List);
    assert!(back());
    assert!(!back(), "Back closes from the form");
    STATE.with_borrow_mut(|s| (s.view, s.from_form) = (View::Setup, true));
    assert!(back());
    assert_eq!(STATE.with_borrow(|s| s.view), View::Form);
    STATE.with_borrow_mut(|s| s.view = View::Pick);
    assert!(!back(), "nobody asked for the panel: Back closes");
}

#[test]
fn an_answer_counts_only_for_the_one_who_asked() {
    let mut s = State { view: View::Steps, attempt: 2, link: Link::Busy, form: 1, saving: true, ..Default::default() };
    act::reply(&mut s, &serde_json::json!({"op": "connect", "tag": 1, "data": {}}));
    assert_eq!(s.link, Link::Busy, "a stale answer");
    act::reply(&mut s, &serde_json::json!({"op": "connect", "tag": 2, "err": "This link is not a calendar."}));
    assert_eq!(s.link, Link::Failed(Msg::Core("This link is not a calendar.".into())));
    act::reply(&mut s, &serde_json::json!({"op": "create", "tag": 1, "data": {"link": "https://calendar.google.com/x", "meet": null}}));
    assert_eq!((s.saving, s.result), (false, Some(("https://calendar.google.com/x".to_owned(), None))));
}

/// A click outside must not close the panel while something typed or awaited would be lost.
#[test]
fn an_outside_click_is_held_off_in_setup_steps_and_while_saving() {
    let hold = crate::panels::PANELS[crate::panels::index(NAME).unwrap()].def.hold;
    for (view, held) in [(View::Form, false), (View::List, false), (View::Setup, true), (View::Pick, false), (View::Steps, true)] {
        STATE.with_borrow_mut(|s| (s.view, s.saving) = (view, false));
        assert_eq!(hold(), held, "{view:?}");
    }
    STATE.with_borrow_mut(|s| (s.view, s.saving) = (View::Form, true));
    assert!(hold(), "a save that runs");
}

/// One open per ring; after a failed open Join works again and the error shows.
#[test]
fn a_second_join_press_waits_for_the_first_open() {
    let press = || STATE.with_borrow_mut(|s| act::begin_ring_join(s, "m1"));
    assert!(press());
    assert!(!press(), "the browser is opening already");
    act::event("meeting-reply", &serde_json::json!({"op": "open", "tag": io::From::Ring as u64, "id": "m1", "err": "No browser."}));
    STATE.with_borrow(|s| assert_eq!(s.join_failed, Some(("m1".into(), Msg::Core("No browser.".into())))));
    assert!(press(), "Join works again");
}

/// Stop alarm does not wait for Join; the late answer of the browser then leaves the alarm alone.
#[test]
fn a_late_open_does_not_touch_an_alarm_that_was_stopped() {
    STATE.with_borrow_mut(|s| assert!(act::begin_ring_join(s, "gone")));
    act::event("meeting-reply", &serde_json::json!({"op": "open", "tag": io::From::Ring as u64, "id": "gone", "err": null}));
    STATE.with_borrow(|s| assert!(s.ring_opening.is_none() && !s.cards.iter().any(|c| c.1 == Msg::Word(words::W::JoinOpening))));
}

/// Esc and Back still close; the typed Client ID is there when the panel opens again.
#[test]
fn the_typed_client_id_outlives_the_window() {
    STATE.with_borrow_mut(|s| (s.view, s.client_id) = (View::Setup, "123.apps.googleusercontent.com".into()));
    closed();
    STATE.with_borrow(|s| assert_eq!((s.view, s.client_id.as_str()), (View::Form, "123.apps.googleusercontent.com")));
    assert!(typed(), "an update waits for the typed Client ID");
    STATE.with_borrow_mut(|s| s.client_id.clear());
    assert!(!typed());
}

#[test]
fn a_second_save_keeps_the_event_id_until_google_confirms() {
    let dir = std::env::temp_dir();
    let mut s = State { google: "on".into(), length: 30, dir, ..Default::default() };
    act::save(&mut s, "Plan".into());
    let first = s.event_id.clone().expect("an id");
    act::reply(&mut s, &serde_json::json!({"op": "create", "tag": 0, "err": "Could not reach Google."}));
    act::save(&mut s, "Plan, edited".into());
    assert_eq!(s.event_id.as_deref(), Some(first.as_str()), "the same event");
    assert_eq!(act::draft(&mut s, "Plan".into()).id.as_deref(), Some(first.as_str()));
    act::reply(&mut s, &serde_json::json!({"op": "create", "tag": 0, "data": {"link": "https://calendar.google.com/x", "meet": null}}));
    assert_eq!(s.event_id, None, "the next event is a new one");
}

#[test]
fn a_save_that_ends_after_the_form_closed_says_so() {
    let mut s = State { form: 2, saving: true, ..Default::default() };
    act::reply(&mut s, &serde_json::json!({"op": "create", "tag": 1, "data": {"link": "https://calendar.google.com/x", "meet": null}}));
    assert!(s.cards.iter().any(|c| c.1 == Msg::Word(words::W::GcSaved)));
}

/// The form opened yesterday evening and Save comes after midnight: the chosen day stays.
#[test]
fn the_day_counts_from_the_date_of_the_form() {
    use chrono::Days;
    let yesterday = Local::now().date_naive() - Days::new(1);
    let mut s = State { when: Some(When { day: 1, mins: 600 }), base: yesterday, ..Default::default() };
    assert_eq!(act::draft(&mut s, "x".into()).start_ms, When { day: 0, mins: 600 }.start_ms(Local::now().date_naive()));
}

#[test]
fn after_not_this_on_a_pasted_link_nothing_claims_to_watch() {
    let mut s = State { view: View::Steps, ..Default::default() };
    act::paste(&mut s, "https://calendar.google.com/calendar/ical/a%40b.com/private-0123456789abcdef/basic.ics".into());
    act::reject(&mut s);
    assert!(s.no_watch && s.link == Link::Wait);
}

#[test]
fn a_pasted_link_shows_its_host_only() {
    let mut s = State { view: View::Steps, ..Default::default() };
    act::paste(&mut s, "https://calendar.google.com/calendar/ical/a%40b.com/private-0123456789abcdef/basic.ics".into());
    assert_eq!(s.link, Link::Found);
    assert!(!s.masked.contains("0123456789"), "the secret part stays in the core");
    act::paste(&mut s, "hello".into());
    assert!(matches!(s.link, Link::Failed(_)) && s.masked.is_empty());
}

#[test]
fn the_time_zone_of_the_pc_has_an_iana_name() {
    assert!(zone().is_some_and(|z| z.contains('/') || z == "UTC"));
}

/// The dev data folder and the dev credential names go together; the release changes both.
#[test]
fn the_dev_build_keeps_its_own_calendar_logins() {
    use crate::backend::{CALENDAR_SPACE, FOLDER};
    assert_eq!(CALENDAR_SPACE, if FOLDER.ends_with("rust-trial") { "mimi-trial." } else { "" });
    assert!(!CALENDAR_SPACE.starts_with("mimi."));
}

#[test]
fn a_typed_title_holds_an_update_until_the_event_is_made() {
    STATE.with_borrow_mut(|s| (s.view, s.title) = (View::Form, "Team".into()));
    assert!(crate::panels::update::typed());
    // The list, and the calendar picker opened from it, keep the title: Back returns to the form.
    for view in [View::List, View::Pick] {
        STATE.with_borrow_mut(|s| s.view = view);
        assert!(crate::panels::update::typed());
    }
    STATE.with_borrow_mut(|s| s.result = Some((String::new(), None)));
    assert!(!crate::panels::update::typed());
    STATE.with_borrow_mut(|s| (s.result, s.title) = (None, "  ".into()));
    assert!(!crate::panels::update::typed());
}

#[test]
fn a_typed_event_is_kept_for_10_minutes_after_the_panel_is_left() {
    let base = NaiveDate::from_ymd_opt(2026, 9, 17).unwrap();
    let when = Some(When { day: 2, mins: 600 });
    STATE.with_borrow_mut(|s| (s.title, s.when, s.base, s.length, s.meet, s.named) = ("Team".into(), when, base, 60, false, true));
    closed_at(1_000);
    STATE.with_borrow_mut(|s| {
        assert!(s.unsaved(1_000 + PARKED_MS), "an update waits");
        s.revive(1_000 + PARKED_MS);
        assert_eq!((s.title.as_str(), s.when, s.base, s.length, s.meet), ("Team", when, base, 60, false));
        assert!(!s.named, "the new window gets the text");
        assert_eq!((s.parked, s.form), (None, 1));
    });

    closed_at(2_000);
    STATE.with_borrow_mut(|s| {
        assert!(!s.unsaved(2_001 + PARKED_MS), "an update does not wait");
        s.revive(2_001 + PARKED_MS);
        assert_eq!((s.title.as_str(), s.when, s.length, s.parked), ("", None, 30, None));
    });
}

#[test]
fn a_saved_event_leaves_no_draft() {
    STATE.with_borrow_mut(|s| (s.title, s.length, s.result) = ("Team".into(), 60, Some((String::new(), None))));
    closed_at(0);
    STATE.with_borrow(|s| assert_eq!((s.title.as_str(), s.length, s.parked, s.result.is_some()), ("", 30, None, false)));

    // The answer comes after the panel was left: a failure keeps the form, success drops it.
    let mut s = State { title: "Team".into(), form: 2, saving: true, parked: Some(0), ..Default::default() };
    act::reply(&mut s, &serde_json::json!({"op": "create", "tag": 1, "err": "Could not reach Google."}));
    assert_eq!(s.title, "Team");
    s.saving = true;
    act::reply(&mut s, &serde_json::json!({"op": "create", "tag": 1, "data": {"link": "x", "meet": null}}));
    assert_eq!((s.title.as_str(), s.parked), ("", None));
}
