use super::view::{day_label, phase, rows_below, sections, shown_hero, why_word};
use super::*;
use chrono::NaiveDate;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter, update_timers_and_animations};
use slint::{ComponentHandle, PlatformError};
use std::rc::Rc;

fn now() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, 25).unwrap().and_hms_opt(10, 0, 0).unwrap()
}

fn mk(texts: &[&str]) -> Doc {
    let mut d = Doc { v: 1, day: "2026-12-25".into(), ..Doc::default() };
    for t in texts {
        list::add(&mut d, &parse::parse_task(t, now(), 0)).unwrap();
    }
    d
}

#[test]
fn the_phase_follows_the_one_thing() {
    let mut d = mk(&["plain"]);
    let p = |d: &Doc, running| phase(d, list::hero(d, now()), running, now());
    assert_eq!((p(&Doc::default(), false), p(&d, false)), (0, 1));
    d.bind = Some(Bind { id: "t1".into(), state: "run".into() });
    assert_eq!((p(&d, true), p(&d, false)), (3, 1));
    d.bind = Some(Bind { id: "t1".into(), state: "ask".into() });
    assert_eq!(p(&d, false), 4);
    assert_eq!(p(&mk(&["tea at 10:00"]), false), 2);
}

#[test]
fn see_all_has_a_header_per_group_and_done_folds() {
    let mut d = mk(&["a", "b tomorrow", "c"]);
    assert!(list::finish(&mut d, "t3", now()));
    let shape = |open| sections(&d, open, now()).iter().map(|(h, n, t)| t.map_or_else(|| format!("{h}:{n}"), |t| t.text.clone())).collect::<Vec<_>>();
    assert_eq!(shape(false), ["0:1", "A", "2:1", "B", "3:1"]);
    assert_eq!(shape(true), ["0:1", "A", "2:1", "B", "3:1", "C"]);
}

#[test]
fn near_days_are_the_words_of_the_words_file() {
    let words = include_str!("../../ui/panels/today.words.slint");
    for lang in 0..3 {
        view::LANG.set(lang);
        for (ahead, name) in [(0, "alarm-today"), (1, "alarm-tomorrow")] {
            let label = day_label(now().date() + chrono::Duration::days(ahead), now());
            let line = words.lines().find(|l| l.contains(&format!("{name}:"))).unwrap();
            assert!(line.contains(&format!("\"{label}\"")), "{line} {label}");
        }
    }
    view::LANG.set(0);
    assert_eq!(day_label(NaiveDate::from_ymd_opt(2026, 12, 29).unwrap(), now()), "Tue 29");
}

#[test]
fn a_new_day_is_said_also_while_the_app_runs() {
    assert_eq!(start_message("ok", "", 2), Some((Word::MovedOver, "2".into())));
    assert_eq!(start_message("ok", "", 0), None);
    assert_eq!(start_message("unreadable", "", 2), Some((Word::Unreadable, String::new())), "a problem goes first");
}

#[test]
fn an_edit_outlives_a_new_day_while_its_task_exists() {
    let mut s = State { doc: mk(&["a"]), edit: Some("t1".into()), ..State::default() };
    drop_gone_edit(&mut s);
    assert_eq!((s.edit.as_deref(), s.refocus), (Some("t1"), 0));
    s.doc.tasks.clear();
    drop_gone_edit(&mut s);
    assert_eq!((s.edit, s.refocus), (None, 1));
}

#[test]
fn a_task_in_edit_stays_on_the_panel() {
    let d = mk(&["a", "b", "c", "d"]);
    let shown = |edit| shown_hero(&d, edit, now()).map(|t| t.text.clone()).unwrap();
    assert_eq!(shown(None), "A");
    assert_eq!(shown(Some("t2")), "A", "a row that shows keeps its place");
    assert_eq!(shown(Some("t4")), "D", "a task out of sight takes the card");
}

#[test]
fn a_failed_save_keeps_the_undo_key() {
    let mut s = State { dirty: true, ..State::default() };
    say(&mut s, Word::Done, vec![Key::Undo]);
    assert_eq!(s.toast.as_ref().unwrap().keys, [Key::Undo]);
    warn(&mut s, Word::Saved, 3000);
    let toast = s.toast.unwrap();
    assert_eq!((toast.word, toast.keys, toast.ms), (Word::Saved, vec![Key::Undo], 6000), "the recovery line keeps it too");
}

#[test]
fn the_rows_under_the_foot_of_see_all_are_counted() {
    // Header, two rows, header, two rows: the rows start at 32, 72, 144, 184.
    let list = [true, false, false, true, false, false];
    assert_eq!([0.0, 144.0, 185.0].map(|lim| rows_below(list.into_iter(), lim)), [4, 2, 0]);
}

#[test]
fn an_empty_list_says_why_when_the_file_is_the_cause() {
    assert_eq!(why_word("unreadable", true), Some(Word::Unreadable));
    assert_eq!(why_word("newer", true), Some(Word::Newer));
    assert_eq!((why_word("ok", true), why_word("unreadable", false)), (None, None));
}

#[test]
fn a_due_card_goes_with_its_task_and_counts_take_their_form() {
    let mut s = State { doc: mk(&["tea at 11:00"]), ..State::default() };
    assert_eq!(notice_card::add(&mut s, "one", Some("t1"), 1).as_deref(), Some("t1"));
    assert_eq!(notice_card::add(&mut s, "one", Some("gone"), 1), None);
    assert_eq!(notice_card::add(&mut s, "several", None, 3).as_deref(), Some("!sum"));
    notice_card::add(&mut s, "many", None, 2);
    notice_card::add(&mut s, "several", None, 1);
    let sum = s.due.iter().find(|d| d.card == "!sum").unwrap();
    assert_eq!((sum.count, sum.away, s.due.len()), (6, true, 2), "counts add up in one card");
    assert!(notice_card::drop_stale(&mut s).is_empty());
    assert!(list::finish(&mut s.doc, "t1", now()));
    assert_eq!(notice_card::drop_stale(&mut s), ["t1"]);
    assert_eq!(s.due.len(), 1, "the count stays");
    assert_eq!([1, 2, 5, 11, 12, 21, 22].map(|n| notice_card::plural(1, n)), [0, 1, 2, 2, 2, 0, 1]);
    assert_eq!([1, 2, 21].map(|n| notice_card::plural(0, n)), [0, 2, 2]);
}

#[test]
fn an_edit_stays_over_a_ring_while_its_task_exists() {
    let edit_of = |id: &str| {
        with(|s| {
            (s.doc, s.status, s.edit, s.edit_draft) = (mk(&["tea"]), "ok", Some(id.into()), "tea at five".into());
        });
        opened();
        with(|s| (s.edit.clone(), s.edit_draft.clone()))
    };
    assert_eq!(edit_of("t1"), (Some("t1".into()), "tea at five".into()));
    assert_eq!(edit_of("t9").0, None);
}

#[test]
fn a_page_that_fades_out_does_not_count_as_shown() {
    SHOWN.set(false);
    assert!(!on_screen());
    SHOWN.set(true);
    assert!(on_screen());
}

/// Slint keeps its platform per thread, so each test has its own.
struct Headless(Rc<MinimalSoftwareWindow>);

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

#[test]
fn the_parser_patterns_wait_for_a_text_field() {
    slint::platform::set_platform(Box::new(Headless(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer)))).unwrap();
    let ui = PanelWindow::new().unwrap();
    wire(&ui);
    ui.set_page(super::super::index("today").unwrap() as i32);
    ui.show().unwrap();
    update_timers_and_animations();
    assert!(!WARM.get(), "the page alone");
    // A hotkey puts the keys into the add field.
    ui.global::<TodayData>().set_grab(1);
    update_timers_and_animations();
    assert!(WARM.get());
}
