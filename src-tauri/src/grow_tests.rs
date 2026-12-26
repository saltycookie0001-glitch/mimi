use super::file::{load, NEWER, UNREADABLE};
use super::*;
use std::path::PathBuf;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-grow-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_table_is_valid_and_matches_the_design() {
    let t = table();
    assert_eq!(t.len(), 8);
    let at: Vec<u32> = t.iter().map(|p| p.at).collect();
    assert_eq!(at, [1, 3, 5, 7, 9, 13, 18, 25]);
    assert!(t.windows(2).all(|w| w[0].at < w[1].at), "ascending");
    assert!(t.iter().all(|p| ["hat", "glaze", "tint", "mood"].contains(&p.kind.as_str())));
    let mut ids: Vec<&str> = t.iter().map(|p| p.id.as_str()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 8, "unique ids");
    assert_eq!(known("teapot").unwrap().kind, "hat");
    assert_eq!(known("blush").unwrap().kind, "tint");
}

#[test]
fn a_piece_fires_exactly_at_its_threshold() {
    let mut d = Data::default();
    let mut fired = Vec::new();
    for n in 1..=40 {
        if let Some(id) = count_one(&mut d) {
            fired.push((n, id));
        }
    }
    let want: Vec<(u32, String)> = [(1, "beret"), (3, "wink"), (5, "celadon"), (7, "blush"), (9, "teapot"), (13, "honey"), (18, "sprout"), (25, "starry")]
        .iter()
        .map(|(n, id)| (*n, id.to_string()))
        .collect();
    assert_eq!(fired, want);
    assert_eq!(d.sessions, 40);
}

#[test]
fn the_import_takes_the_larger_of_days_and_best_and_runs_once() {
    let mut d = Data::default();
    import(&mut d, 6, 2);
    assert_eq!(d.sessions, 6);
    assert!(d.imported && d.welcome);
    assert_eq!(d.seen, ["beret", "wink", "celadon"], "6 sessions: three pieces, all seen: no reward scene");
    import(&mut d, 99, 99);
    assert_eq!(d.sessions, 6, "a second import changes nothing");
    let mut e = Data::default();
    import(&mut e, 3, 40);
    assert_eq!(e.sessions, 40, "the best streak survives the day trim");
    assert_eq!(e.seen.len(), 8);
    let mut z = Data::default();
    import(&mut z, 0, 0);
    assert!(z.imported && !z.welcome && z.seen.is_empty(), "a new user: nothing to welcome");
}

#[test]
fn a_session_of_the_same_start_is_not_counted_twice() {
    // focus::spawn: import first (history as loaded), then the late session counts once through bump.
    let mut d = Data::default();
    import(&mut d, 8, 3);
    assert_eq!(count_one(&mut d).as_deref(), Some("teapot"));
    assert_eq!(d.sessions, 9);
    import(&mut d, 9, 3); // the next start sees the saved flag: no import
    assert_eq!(d.sessions, 9);
}

#[test]
fn the_import_never_lowers_the_counter() {
    let mut d = Data { sessions: 12, ..Data::default() };
    import(&mut d, 4, 4);
    assert_eq!(d.sessions, 12);
}

#[test]
fn wearing_is_checked_one_per_kind() {
    let mut d = Data { sessions: 9, ..Data::default() };
    assert!(wear(&mut d, "nope").is_err());
    assert!(wear(&mut d, "honey").is_err(), "not earned");
    assert_eq!(d.worn, Worn::default());
    wear(&mut d, "beret").unwrap();
    wear(&mut d, "teapot").unwrap();
    assert_eq!(d.worn.hat.as_deref(), Some("teapot"), "one hat: the new one replaces the old one");
    wear(&mut d, "celadon").unwrap();
    wear(&mut d, "wink").unwrap();
    wear(&mut d, "blush").unwrap();
    assert_eq!((d.worn.glaze.as_deref(), d.worn.mood.as_deref(), d.worn.tint.as_deref()), (Some("celadon"), Some("wink"), Some("blush")));
    wear(&mut d, "teapot").unwrap();
    assert_eq!(d.worn.hat, None, "the same piece again takes it off");
}

#[test]
fn clean_drops_unknown_unearned_and_misplaced_pieces() {
    let mut d = Data {
        sessions: 5,
        worn: Worn { hat: Some("celadon".into()), glaze: Some("honey".into()), tint: Some("ghost".into()), mood: Some("wink".into()) },
        seen: vec!["beret".into(), "beret".into(), "ghost".into(), "starry".into(), "wink".into()],
        ..Data::default()
    };
    clean(&mut d);
    assert_eq!(d.worn, Worn { mood: Some("wink".into()), ..Worn::default() }, "a glaze in the hat slot, an unearned and an unknown piece are gone");
    assert_eq!(d.seen, ["beret", "wink"]);
}

#[test]
fn mark_seen_ignores_unknown_and_unearned_ids() {
    let mut d = Data { sessions: 3, ..Data::default() };
    mark_seen(&mut d, &["beret".into(), "beret".into(), "starry".into(), "x".into()]);
    assert_eq!(d.seen, ["beret"]);
}

#[test]
fn a_missing_file_is_a_fresh_start_and_a_damaged_one_is_kept_as_bad() {
    let dir = temp("corrupt");
    let path = dir.join("grow.json");
    let l = load(&path);
    assert!(l.mode == OK && l.d.sessions == 0 && !l.d.imported);
    std::fs::write(&path, "{ this is not json").unwrap();
    let l = load(&path);
    assert!(l.mode == OK && l.d.sessions == 0 && !l.d.imported, "no panic, fresh data");
    assert!(!path.exists() && dir.join("grow.json.bad").exists());
    std::fs::write(&path, [0xff, 0xfe, 0x00, 0x9c]).unwrap();
    assert_eq!(load(&path).mode, OK, "bytes that are not text are damaged, not unreadable");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_file_gives_back_what_can_be_read() {
    let dir = temp("salvage");
    let path = dir.join("grow.json");
    std::fs::write(&path, r#"{"v":1,"sessions":12,"worn":{"hat":"beret","mood":"wink"},"seen":["beret","wink"],"imported":"yes"}"#).unwrap();
    let l = load(&path);
    assert_eq!((l.d.sessions, l.d.worn.hat.as_deref(), l.d.worn.mood.as_deref(), l.d.seen.len()), (12, Some("beret"), Some("wink"), 2), "one wrong field only");
    assert!(dir.join("grow.json.bad").exists());
    std::fs::write(&path, r#"{"v":1,"sessions": 17 ,"worn":{"hat":"ber"#).unwrap();
    assert_eq!(load(&path).d.sessions, 17, "a cut file: the number is still found");
    std::fs::write(&path, r#"{"sessions":"many"}"#).unwrap();
    assert_eq!(load(&path).d.sessions, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_import_never_lowers_a_salvaged_count_and_gives_no_second_welcome() {
    let dir = temp("salvage-import");
    let path = dir.join("grow.json");
    std::fs::write(&path, r#"{"sessions":12,"seen":["beret","wink","celadon","blush","teapot"],"imported":"x"}"#).unwrap();
    let l = start(&path, Some((4, 4)));
    assert_eq!(l.d.sessions, 12, "the history is lower: the count stays");
    assert!(l.d.imported && !l.d.welcome, "its pieces were seen already: no welcome line");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_last_good_copy_saves_the_pieces_after_a_lost_file() {
    let dir = temp("backup");
    let path = dir.join("grow.json");
    let mut d = Data { sessions: 9, imported: true, ..Data::default() };
    wear(&mut d, "teapot").unwrap();
    assert!(save_to(&path, &d));
    d.sessions = 10;
    assert!(save_to(&path, &d), "the second save copies the first file to .bak");
    assert!(dir.join("grow.json.bak").exists());
    std::fs::write(&path, "garbage").unwrap();
    std::fs::write(&path, "garbage").unwrap();
    let l = load(&path);
    assert!(l.d.sessions >= 9 && l.d.worn.hat.as_deref() == Some("teapot"), "the damaged file joins the backup");
    std::fs::remove_file(&path).ok();
    let l = load(&path);
    assert_eq!((l.mode, l.d.worn.hat.as_deref()), (OK, Some("teapot")), "a missing file comes back from the backup");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_file_is_never_taken_as_the_last_good_copy() {
    let dir = temp("backup-bad");
    let path = dir.join("grow.json");
    let d = Data { sessions: 9, ..Data::default() };
    assert!(save_to(&path, &d));
    std::fs::write(&path, "{ damaged").unwrap();
    assert!(save_to(&path, &Data { sessions: 10, ..Data::default() }));
    let bak: Data = serde_json::from_str(&std::fs::read_to_string(dir.join("grow.json.bak")).unwrap_or_default()).unwrap_or_default();
    assert_eq!(bak.sessions, 0, "no backup was made from the damaged file, and none is invented");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_of_a_newer_version_is_read_but_not_rewritten() {
    let dir = temp("newer");
    let path = dir.join("grow.json");
    std::fs::write(&path, r#"{"v":2,"sessions":30,"future":{"x":1}}"#).unwrap();
    let l = load(&path);
    assert_eq!((l.mode, l.d.sessions), (NEWER, 30));
    let mut d = l.d;
    assert_eq!(settle(&path, &mut d, NEWER), NEWER);
    assert!(path.exists() && !dir.join("grow.json.bad").exists(), "not renamed");
    std::fs::write(&path, r#"{"v":2,"sessions":"x"}"#).unwrap();
    assert_eq!(load(&path).mode, NEWER, "a newer file that this version cannot parse is still not touched");
    assert!(path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unreadable_file_is_looked_at_again_at_the_next_save() {
    let dir = temp("unreadable");
    let path = dir.join("grow.json");
    std::fs::create_dir_all(&path).unwrap(); // a directory in its place: it cannot be read as a file
    let l = load(&path);
    assert_eq!(l.mode, UNREADABLE);
    let mut d = Data { sessions: 3, ..Data::default() };
    assert_eq!(settle(&path, &mut d, UNREADABLE), UNREADABLE, "still locked: nothing is written");
    std::fs::remove_dir_all(&path).unwrap();
    std::fs::write(&path, r#"{"sessions":20,"worn":{"hat":"beret"}}"#).unwrap();
    assert_eq!(settle(&path, &mut d, UNREADABLE), OK);
    assert_eq!((d.sessions, d.worn.hat.as_deref()), (23, Some("beret")), "the 3 new sessions add to the 20 of the file: nothing is lost");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn no_import_when_the_focus_history_could_not_be_read() {
    let dir = temp("nohistory");
    let path = dir.join("grow.json");
    let l = start(&path, None);
    assert!(!l.d.imported && l.d.sessions == 0, "the import waits");
    let l = start(&path, Some((0, 0)));
    assert!(l.d.imported, "an empty history is a valid history");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_and_load_round_trip_and_a_partial_file_loads() {
    let dir = temp("roundtrip");
    let path = dir.join("grow.json");
    let mut d = Data { sessions: 9, imported: true, ..Data::default() };
    wear(&mut d, "teapot").unwrap();
    mark_seen(&mut d, &["beret".into()]);
    assert!(save_to(&path, &d));
    assert!(!dir.join("grow.tmp").exists(), "the temp file is renamed");
    let back = load(&path).d;
    assert_eq!((back.sessions, back.worn.hat.as_deref(), back.seen.clone()), (9, Some("teapot"), vec!["beret".to_string()]));
    std::fs::write(&path, r#"{"sessions":4,"extra":true,"worn":{"mood":"wink","hat":"beret"}}"#).unwrap();
    let p = load(&path).d;
    assert_eq!((p.sessions, p.worn.mood.as_deref(), p.worn.hat.as_deref(), p.imported), (4, Some("wink"), Some("beret"), false));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_huge_counter_in_the_file_is_capped() {
    let dir = temp("cap");
    let path = dir.join("grow.json");
    std::fs::write(&path, r#"{"sessions":4000000000}"#).unwrap();
    assert_eq!(load(&path).d.sessions, MAX_SESSIONS);
    let _ = std::fs::remove_dir_all(&dir);
}
