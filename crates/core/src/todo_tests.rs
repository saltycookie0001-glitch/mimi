//! Tests of todo.rs and todo_file.rs: the checks of a list, the day rollover, the due watch (sleep, snooze, ring) and the file rules.
use super::file::{NEWER, OK, PAUSES, UNREADABLE, WRITES, load, save_to, settle, write_text};
use super::*;
use std::path::PathBuf;

fn day(s: &str) -> NaiveDate {
    pdate(s).unwrap()
}
fn at(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap()
}
fn task(id: &str, text: &str, date: &str, time: Option<&str>) -> Task {
    Task { id: id.into(), text: text.into(), date: date.into(), time: time.map(String::from), ord: 1, carried: false, done: None }
}
fn doc(day_: &str, tasks: Vec<Task>) -> Doc {
    Doc { v: 1, day: day_.into(), tasks, ..Doc::default() }
}
fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-todo-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
const TODAY: &str = "2026-12-25";

// ---- sanitize ----
#[test]
fn a_long_title_is_cut_and_an_empty_one_is_dropped() {
    let mut d = doc(TODAY, vec![task("a", &"x".repeat(300), TODAY, None), task("b", "   ", TODAY, None)]);
    assert_eq!(sanitize(&mut d, day(TODAY)), 2);
    assert_eq!(d.tasks.len(), 1);
    assert_eq!(d.tasks[0].text.chars().count(), MAX_TITLE);
}

#[test]
fn ids_are_made_unique_and_nothing_is_lost() {
    let mut d = doc(TODAY, vec![task("a", "one", TODAY, None), task("a", "two", TODAY, None), task("bad id!", "three", TODAY, None)]);
    sanitize(&mut d, day(TODAY));
    let ids: HashSet<_> = d.tasks.iter().map(|t| t.id.clone()).collect();
    assert_eq!((d.tasks.len(), ids.len()), (3, 3));
}

#[test]
fn bad_date_time_and_done_are_repaired_not_dropped() {
    let mut t = task("a", "x", "nonsense", Some("25:99"));
    t.done = Some("yesterday".into());
    let mut d = doc(TODAY, vec![t]);
    sanitize(&mut d, day(TODAY));
    assert_eq!((d.tasks[0].date.as_str(), d.tasks[0].time.clone(), d.tasks[0].done.clone()), (TODAY, None, None));
}

#[test]
fn the_pin_and_the_focus_link_need_an_open_task() {
    let mut done = task("b", "y", TODAY, None);
    done.done = Some("2026-12-25T10:00:00".into());
    let mut d = doc(TODAY, vec![task("a", "x", TODAY, None), done]);
    d.one = Some("b".into());
    d.bind = Some(Bind { id: "a".into(), state: "weird".into() });
    sanitize(&mut d, day(TODAY));
    assert_eq!((d.one, d.bind), (None, None));
}

#[test]
fn the_list_has_a_hard_limit() {
    let mut d = doc(TODAY, (0..MAX_TASKS + 5).map(|i| task(&format!("t{i}"), "x", TODAY, None)).collect());
    assert_eq!(sanitize(&mut d, day(TODAY)), 5);
    assert_eq!(d.tasks.len(), MAX_TASKS);
}

// ---- rollover ----
#[test]
fn rollover_moves_open_tasks_once_and_drops_old_done_ones() {
    let mut old_done = task("c", "done", "2026-12-24", None);
    old_done.done = Some("2026-12-24T18:00:00".into());
    let mut d = doc("2026-12-24", vec![task("a", "timed", "2026-12-24", Some("15:00")), task("b", "later", "2026-12-27", Some("10:00")), old_done]);
    d.one = Some("a".into());
    assert_eq!(rollover(&mut d, day(TODAY)), 1);
    assert_eq!(d.tasks.len(), 2);
    let a = &d.tasks[0];
    assert_eq!((a.date.as_str(), a.carried, a.time.clone()), (TODAY, true, None));
    assert_eq!(d.tasks[1].date, "2026-12-27", "a task of a later day is not touched");
    assert_eq!((d.one.clone(), d.day.as_str()), (None, TODAY));
    // a second run, or a stale page that saves again, moves nothing
    assert_eq!(rollover(&mut d, day(TODAY)), 0);
    assert_eq!(d.tasks.len(), 2);
}

#[test]
fn rollover_after_days_off_and_a_clock_set_back() {
    let mut d = doc("2026-12-01", vec![task("a", "x", "2026-12-01", None)]);
    assert_eq!(rollover(&mut d, day(TODAY)), 1);
    assert_eq!(d.tasks[0].date, TODAY);
    let mut back = doc("2026-12-30", vec![task("a", "x", TODAY, Some("09:00"))]);
    assert_eq!(rollover(&mut back, day(TODAY)), 0, "a clock set back does nothing");
    assert_eq!((back.tasks[0].time.clone(), back.tasks[0].carried), (Some("09:00".into()), false));
}

#[test]
fn a_done_task_finished_today_stays_for_today() {
    let mut t = task("a", "x", "2026-12-26", None);
    t.done = Some("2026-12-25T09:00:00".into()); // ticked early in See all
    let mut d = doc("2026-12-24", vec![t]);
    rollover(&mut d, day(TODAY));
    assert_eq!(d.tasks.len(), 1);
}

// ---- due watch ----
fn watch(tasks: Vec<Task>, wm: &str) -> Doc {
    let mut d = doc(TODAY, tasks);
    d.due = wm.into();
    d
}
const W0: &str = "2026-12-25T08:59:59";

#[test]
fn a_task_time_is_announced_once() {
    let mut d = watch(vec![task("a", "x", TODAY, Some("09:00"))], W0);
    assert_eq!(due_step(&mut d, at("2026-12-25 09:00:00"), false), Some(Due::One("a".into())));
    assert_eq!(due_step(&mut d, at("2026-12-25 09:00:01"), false), None);
    assert_eq!(due_step(&mut d, at("2026-12-25 09:00:02"), false), None);
}

#[test]
fn ten_minutes_later_arms_the_notice_again() {
    let mut d = watch(vec![task("a", "x", TODAY, Some("09:00"))], W0);
    assert!(due_step(&mut d, at("2026-12-25 09:00:00"), false).is_some());
    d.tasks[0].time = Some("09:10".into());
    assert_eq!(due_step(&mut d, at("2026-12-25 09:09:59"), false), None);
    assert_eq!(due_step(&mut d, at("2026-12-25 09:10:00"), false), Some(Due::One("a".into())));
}

#[test]
fn a_time_already_past_when_saved_does_not_fire() {
    let mut d = watch(vec![], "2026-12-25T10:00:00");
    d.tasks.push(task("a", "x", TODAY, Some("09:30"))); // added at 10:00 with a time in the past
    assert_eq!(due_step(&mut d, at("2026-12-25 10:00:01"), false), None);
}

#[test]
fn sleep_gives_one_calm_summary_and_no_flood() {
    let mut d = watch(vec![task("a", "x", TODAY, Some("09:30")), task("b", "y", TODAY, Some("10:15")), task("c", "z", TODAY, Some("13:00"))], "2026-12-25T09:00:00");
    assert_eq!(due_step(&mut d, at("2026-12-25 11:00:00"), false), Some(Due::Many(2)), "the PC slept from 9:00 to 11:00");
    assert_eq!(due_step(&mut d, at("2026-12-25 11:00:01"), false), None);
    // one task that came due during a long gap is still a summary, not a late single notice
    let mut one = watch(vec![task("a", "x", TODAY, Some("09:30"))], "2026-12-25T09:00:00");
    assert_eq!(due_step(&mut one, at("2026-12-25 11:00:00"), false), Some(Due::Many(1)));
}

#[test]
fn a_ring_or_a_full_screen_app_holds_the_notice_back() {
    let mut d = watch(vec![task("a", "x", TODAY, Some("09:00"))], W0);
    assert_eq!(due_step(&mut d, at("2026-12-25 09:00:00"), true), None);
    assert_eq!(d.due, W0, "the watermark waits");
    assert_eq!(due_step(&mut d, at("2026-12-25 09:03:00"), false), Some(Due::Many(1)), "released later: one summary, never lost");
}

#[test]
fn done_tasks_other_days_and_untimed_tasks_never_fire() {
    let mut done = task("a", "x", TODAY, Some("09:00"));
    done.done = Some("2026-12-25T08:00:00".into());
    let mut d = watch(vec![done, task("b", "y", "2026-12-26", Some("09:00")), task("c", "z", TODAY, None)], W0);
    assert_eq!(due_step(&mut d, at("2026-12-25 09:00:00"), false), None);
}

#[test]
fn a_clock_set_back_waits_out_an_hour_but_restarts_after_a_big_jump() {
    let mut d = watch(vec![task("a", "x", TODAY, Some("02:30"))], "2026-12-25T02:59:00");
    assert_eq!(due_step_in(&mut d, at("2026-12-25 02:10:00"), false, true), None, "daylight saving (the UTC offset changed): the repeated hour does not fire 02:30 again");
    assert_eq!(d.due, "2026-12-25T02:59:00");
    // the same step without an offset change is a clock set back by hand: more than 5 minutes ahead starts again from now
    let mut hand = watch(vec![task("a", "x", TODAY, Some("02:30"))], "2026-12-25T02:59:00");
    assert_eq!(due_step(&mut hand, at("2026-12-25 02:10:00"), false), None);
    assert_eq!(hand.due, "2026-12-25T02:10:00");
    let mut small = watch(vec![], "2026-12-25T02:13:00");
    due_step(&mut small, at("2026-12-25 02:10:00"), false);
    assert_eq!(small.due, "2026-12-25T02:13:00", "3 minutes back (a time sync): waited out");
    let mut far = watch(vec![], "2026-12-25T20:00:00");
    due_step(&mut far, at("2026-12-25 09:00:00"), false);
    assert_eq!(far.due, "2026-12-25T09:00:00");
    let mut fresh = watch(vec![], "");
    due_step(&mut fresh, at("2026-12-25 09:00:00"), false);
    assert_eq!(fresh.due, "2026-12-25T09:00:00");
}

// ---- the file ----
fn good(path: &std::path::Path, text: &str) {
    let mut d = doc(TODAY, vec![task("a", text, TODAY, None)]);
    d.seq = 1;
    assert!(save_to(path, &d));
}

#[test]
fn save_and_load_round_trip_with_a_last_good_copy() {
    let dir = temp("rt");
    let p = dir.join("todo.json");
    good(&p, "first");
    good(&p, "second");
    assert_eq!(load(&p, day(TODAY)).doc.tasks[0].text, "second");
    assert!(std::fs::read_to_string(dir.join("todo.json.bak")).unwrap().contains("first"));
    assert!(!dir.join("todo.tmp").exists(), "the temp file was renamed away");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_file_is_kept_as_bad_and_the_copy_is_used() {
    let dir = temp("bad");
    let p = dir.join("todo.json");
    good(&p, "first");
    good(&p, "second");
    std::fs::write(&p, "{ not json").unwrap();
    let l = load(&p, day(TODAY));
    assert_eq!((l.mode, l.note, l.doc.tasks[0].text.as_str()), (OK, "damaged", "first"));
    assert_eq!(std::fs::read_to_string(dir.join("todo.json.bad")).unwrap(), "{ not json");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_file_without_a_copy_starts_empty_but_is_still_kept() {
    let dir = temp("bad2");
    let p = dir.join("todo.json");
    std::fs::write(&p, r#"{"tasks":"oops"}"#).unwrap();
    let l = load(&p, day(TODAY));
    assert_eq!((l.note, l.doc.tasks.len()), ("damaged", 0));
    assert!(dir.join("todo.json.bad").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_repaired_list_keeps_the_original() {
    let dir = temp("repair");
    let p = dir.join("todo.json");
    std::fs::write(&p, r#"{"v":1,"day":"2026-12-25","tasks":[{"id":"a","text":"ok","date":"2026-12-25"},{"id":"b","text":"","date":"2026-12-25"}]}"#).unwrap();
    let l = load(&p, day(TODAY));
    assert_eq!((l.note, l.doc.tasks.len()), ("repaired", 1));
    assert!(std::fs::read_to_string(dir.join("todo.json.bad")).unwrap().contains(r#""id":"b""#));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_file_comes_back_from_the_copy() {
    let dir = temp("miss");
    let p = dir.join("todo.json");
    good(&p, "first");
    good(&p, "second");
    std::fs::remove_file(&p).unwrap();
    let l = load(&p, day(TODAY));
    assert_eq!((l.note, l.doc.tasks[0].text.as_str()), ("restored", "first"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_from_a_newer_mimi_is_never_rewritten() {
    let dir = temp("newer");
    let p = dir.join("todo.json");
    let text = r#"{"v":2,"tasks":[{"id":"a","text":"x","date":"2026-12-25","future":1}]}"#;
    std::fs::write(&p, text).unwrap();
    assert_eq!(load(&p, day(TODAY)).mode, NEWER);
    std::fs::write(&p, r#"{"v":2,"tasks":"changed shape"}"#).unwrap();
    assert_eq!(load(&p, day(TODAY)).mode, NEWER, "also when this version cannot read it");
    assert!(!dir.join("todo.json.bad").exists(), "it is not moved either");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unreadable_file_is_not_written_and_joins_later() {
    let dir = temp("unread");
    let p = dir.join("todo.json");
    std::fs::create_dir_all(&p).unwrap(); // a folder where the file should be: cannot be read as a file
    let l = load(&p, day(TODAY));
    assert_eq!(l.mode, UNREADABLE);
    let mut mem = doc(TODAY, vec![task("m", "new one", TODAY, None)]);
    assert_eq!(settle(&p, &mut mem, day(TODAY)), UNREADABLE);
    std::fs::remove_dir_all(&p).unwrap();
    std::fs::write(&p, r#"{"v":1,"seq":4,"tasks":[{"id":"a","text":"old one","date":"2026-12-25"}]}"#).unwrap();
    assert_eq!(settle(&p, &mut mem, day(TODAY)), OK);
    assert_eq!((mem.tasks.len(), mem.seq), (2, 4), "nothing lost on either side");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Holds a file as a scanner or OneDrive does: nothing can read or replace it until the handle goes.
fn hold(p: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).share_mode(0).open(p).unwrap()
}

fn state(p: &Path, d: Doc, mode: u8) -> State {
    // A writer of its own: the tests run side by side, and one writer keeps one text.
    let saver = Box::leak(Box::new(crate::datafile::Saver::new("todo-save", write_text)));
    State { doc: d, mode, ready: true, path: Some(p.to_path_buf()), moved: 0, note: "", wrote: None, unshown: None, unsaved: false, saver, offset: None, rev: 1, join_rev: 0, joined: Vec::new() }
}

/// What the writer holds is on disk (it writes on its own thread).
fn written(s: &State) {
    assert!(s.saver.flush_within(Duration::from_secs(5)));
}

#[test]
fn a_save_does_not_write_on_the_callers_thread() {
    let dir = temp("offthread");
    let p = dir.join("todo.json");
    let now = today().format(DATE_FMT).to_string();
    let mut s = state(&p, doc(&now, Vec::new()), OK);
    WRITES.with(|n| n.set(0));
    assert_eq!(save_on(&mut s, doc(&now, vec![task("a", "tea", &now, None)])).state, "ok");
    assert_eq!(WRITES.with(|n| n.get()), 0, "the UI thread wrote the file");
    written(&s);
    assert_eq!(texts(&p), ["tea"]);
    let _ = std::fs::remove_dir_all(&dir);
}

fn texts(p: &Path) -> Vec<String> {
    load(p, today()).doc.tasks.into_iter().map(|t| t.text).collect()
}

#[test]
fn a_held_file_from_an_earlier_day_rolls_over_when_it_joins() {
    let dir = temp("joinroll");
    let p = dir.join("todo.json");
    std::fs::write(&p, r#"{"v":1,"day":"2026-12-24","tasks":[{"id":"a","text":"open","date":"2026-12-24","time":"09:00"},{"id":"b","text":"done","date":"2026-12-24","done":"2026-12-24T10:00:00"}]}"#)
        .unwrap();
    let mut mem = doc(TODAY, Vec::new());
    assert_eq!(settle(&p, &mut mem, day(TODAY)), OK);
    let got: Vec<_> = mem.tasks.iter().map(|t| (t.text.as_str(), t.date.as_str(), t.time.as_deref(), t.carried)).collect();
    assert_eq!(got, [("open", TODAY, None, true)]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_still_held_file_is_left_without_a_pause() {
    let dir = temp("nopause");
    let p = dir.join("todo.json");
    good(&p, "old");
    let held = hold(&p);
    PAUSES.with(|n| n.set(0));
    assert_eq!(settle(&p, &mut doc(TODAY, Vec::new()), day(TODAY)), UNREADABLE);
    assert_eq!(PAUSES.with(|n| n.get()), 0, "the 200 ms pause of read() was not reached");
    drop(held);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program shares the file for reading only: the damaged list is read, but cannot move aside.
#[cfg(windows)]
#[test]
fn a_damaged_file_that_cannot_move_is_not_written_over() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = temp("stuckdamaged");
    let p = dir.join("todo.json");
    std::fs::write(&p, "{broken").unwrap();
    let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(&p).unwrap();
    assert_eq!(load(&p, day(TODAY)).mode, UNREADABLE);
    drop(lock);
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "{broken");
    assert_eq!(load(&p, day(TODAY)).mode, OK);
    assert_eq!(std::fs::read_to_string(p.with_extension("json.bad")).unwrap(), "{broken");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_delete_while_the_file_is_held_reaches_it_at_exit() {
    let dir = temp("delheld");
    let p = dir.join("todo.json");
    let now = today().format(DATE_FMT).to_string();
    let mut s = state(&p, doc(&now, Vec::new()), OK);
    let two = doc(&now, vec![task("a", "stays", &now, None), task("b", "goes", &now, None)]);
    assert_eq!(save_on(&mut s, two.clone()).state, "ok");
    written(&s);
    let held = hold(&p);
    let one = doc(&now, vec![two.tasks[0].clone()]);
    save_on(&mut s, one);
    assert!(!s.saver.flush_within(Duration::ZERO), "still held");
    let s: &'static Mutex<State> = Box::leak(Box::new(Mutex::new(s)));
    // While someone else has the state, the exit call still comes back: it answers false at its limit.
    let guard = s.lock().unwrap();
    let (tx, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(flush(s, Duration::from_millis(300))));
    assert_eq!(answer.recv_timeout(Duration::from_secs(20)), Ok(false));
    drop(guard);
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });
    assert!(flush(s, Duration::from_secs(3)));
    release.join().unwrap();
    assert_eq!(texts(&p), ["stays"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn exit_joins_a_file_that_was_held_at_start() {
    let dir = temp("exitjoin");
    let p = dir.join("todo.json");
    good(&p, "old");
    let held = hold(&p);
    let now = today().format(DATE_FMT).to_string();
    let mut s = state(&p, doc(&now, Vec::new()), UNREADABLE);
    assert_eq!(save_on(&mut s, doc(&now, vec![task("m", "new", &now, None)])).state, "unreadable");
    drop(held);
    let s: &'static Mutex<State> = Box::leak(Box::new(Mutex::new(s)));
    assert!(flush(s, Duration::from_secs(2)));
    assert_eq!(texts(&p), ["new", "old"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_due_notice_that_has_not_appeared_is_said_again_after_a_restart() {
    let dir = temp("unshown");
    let p = dir.join("todo.json");
    let mut d = doc(TODAY, vec![task("a", "tea", TODAY, Some("10:00"))]);
    d.due = "2026-12-25T09:59:59".into();
    let mut s = state(&p, d, OK);
    assert!(due_tick(&mut s, at("2026-12-25 10:00:00"), false, false).is_some());
    persist(&mut s, false);
    written(&s);
    assert!(std::fs::read_to_string(&p).unwrap().contains("09:59:59"), "not told yet");
    s.unshown = None; // what today_due_shown does
    persist(&mut s, false);
    written(&s);
    assert!(std::fs::read_to_string(&p).unwrap().contains("10:00:00"));
    assert_eq!(due_tick(&mut s, at("2026-12-25 10:00:01"), false, false), None, "once while the app runs");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_task_with_the_same_id_joins_with_a_new_id() {
    let dir = temp("collide");
    let p = dir.join("todo.json");
    std::fs::write(&p, r#"{"v":1,"seq":2,"tasks":[{"id":"t1","text":"old one","date":"2026-12-25"},{"id":"t2","text":"old two","date":"2026-12-25"}]}"#).unwrap();
    let mut mem = doc(TODAY, vec![task("t1", "new one", TODAY, None)]);
    assert_eq!(settle(&p, &mut mem, day(TODAY)), OK);
    let texts: Vec<&str> = mem.tasks.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(texts, ["new one", "old one", "old two"], "the same id on both sides loses nothing");
    let ids: HashSet<&str> = mem.tasks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids.len(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_write_that_only_moves_the_watermark_keeps_the_older_copy() {
    let dir = temp("bakmark");
    let p = dir.join("todo.json");
    good(&p, "first");
    good(&p, "second");
    let mut d = load(&p, day(TODAY)).doc;
    d.due = "2026-12-25T09:00:00".into();
    assert!(save_to(&p, &d));
    assert!(save_to(&p, &d));
    assert!(std::fs::read_to_string(dir.join("todo.json.bak")).unwrap().contains("first"), "the copy still holds the list before the last change");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_second_damage_does_not_replace_the_first_kept_file() {
    let dir = temp("bad3");
    let p = dir.join("todo.json");
    std::fs::write(&p, "{ first").unwrap();
    load(&p, day(TODAY));
    std::fs::write(&p, "{ second").unwrap();
    load(&p, day(TODAY));
    assert_eq!(std::fs::read_to_string(dir.join("todo.json.bad")).unwrap(), "{ first");
    assert_eq!(std::fs::read_to_string(dir.join("todo.json.bad.1")).unwrap(), "{ second");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_tasks_of_the_same_minute_with_the_owner_here_are_several_not_away() {
    let mut d = watch(vec![task("a", "x", TODAY, Some("09:00")), task("b", "y", TODAY, Some("09:00"))], W0);
    assert_eq!(due_step(&mut d, at("2026-12-25 09:00:00"), false), Some(Due::Several(2)));
}

#[test]
fn a_save_based_on_an_older_revision_keeps_the_joined_tasks() {
    let joined = vec![task("r5", "from the file", TODAY, None)];
    let mut old = doc(TODAY, vec![task("t1", "mine", TODAY, None)]);
    old.rev = 1;
    keep_unseen(&mut old, 2, &joined);
    assert_eq!(old.tasks.len(), 2, "queued before the answer: the joined task is not removed");
    let mut seen = doc(TODAY, vec![task("t1", "mine", TODAY, None)]);
    seen.rev = 2;
    keep_unseen(&mut seen, 2, &joined);
    assert_eq!(seen.tasks.len(), 1, "the page has seen it: a delete stays a delete");
    let mut again = doc(TODAY, vec![task("r5", "from the file", TODAY, None)]);
    again.rev = 0;
    keep_unseen(&mut again, 2, &joined);
    assert_eq!(again.tasks.len(), 1, "no duplicate");
}

#[test]
fn a_joined_task_with_a_clashing_id_gets_a_new_id() {
    let joined = vec![task("t1", "from the file", TODAY, None)];
    let mut d = doc(TODAY, vec![task("t1", "made on the page", TODAY, None)]);
    d.rev = 0;
    keep_unseen(&mut d, 2, &joined);
    assert_eq!(d.tasks.len(), 2, "both tasks stay");
    assert_ne!(d.tasks[0].id, d.tasks[1].id);
    assert_eq!(d.tasks[1].text, "from the file");
}

#[test]
fn stale_temp_files_are_removed_but_the_copy_and_damaged_files_stay() {
    let dir = temp("stale");
    let p = dir.join("todo.json");
    good(&p, "kept");
    std::fs::write(dir.join("todo.json.bak.tmp"), "half").unwrap();
    std::fs::write(dir.join("todo.tmp"), "half").unwrap();
    std::fs::write(dir.join("todo.json.bak"), serde_json::to_string(&doc(TODAY, vec![task("b", "copy", TODAY, None)])).unwrap()).unwrap();
    std::fs::write(dir.join("todo.json.bad"), "{ damaged earlier").unwrap();
    let l = load(&p, day(TODAY));
    assert_eq!(l.doc.tasks[0].text, "kept");
    assert!(!dir.join("todo.json.bak.tmp").exists() && !dir.join("todo.tmp").exists(), "the temp leftovers are gone");
    assert!(dir.join("todo.json.bak").exists() && dir.join("todo.json.bad").exists(), "the last good copy and the damaged file stay");
    // the damaged-file protection still works after the cleanup
    std::fs::write(&p, "{ broken").unwrap();
    let l = load(&p, day(TODAY));
    assert_eq!(l.note, "damaged");
    assert_eq!(l.doc.tasks[0].text, "copy");
    assert_eq!(std::fs::read_to_string(dir.join("todo.json.bad.1")).unwrap(), "{ broken");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_line_is_still_read_after_the_patterns_were_freed() {
    let now = chrono::NaiveDate::from_ymd_opt(2026, 3, 2).unwrap().and_hms_opt(9, 0, 0).unwrap();
    let read = || parse::parse_task("tea at 15:00", now, 0);
    let before = read();
    parse::forget();
    assert_eq!(read(), before);
}
