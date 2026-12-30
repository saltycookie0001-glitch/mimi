//! More tests of grow_file.rs: the salvage merge with the backup, the late join, the backup write.
use super::file::{UNREADABLE, load};
use super::*;
use std::path::PathBuf;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-grow-ftest-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_good(path: &std::path::Path, d: &Data) {
    assert!(save_to(path, d));
}

#[test]
fn a_look_that_was_taken_off_does_not_come_back_from_the_backup() {
    let dir = temp("bak-off");
    let path = dir.join("grow.json");
    let mut d = Data { sessions: 12, imported: true, ..Data::default() };
    wear(&mut d, "beret").unwrap();
    wear(&mut d, "wink").unwrap();
    write_good(&path, &d);
    d.worn = Worn::default();
    write_good(&path, &d); // the .bak now holds the beret and the wink
    std::fs::write(&path, r#"{"sessions":12,"worn":{"hat":null,"mood":"wink"},"imported":"x"}"#).unwrap(); // one wrong field: damaged, but the worn slots are readable
    let l = load(&path);
    assert_eq!((l.d.worn.hat.as_deref(), l.d.worn.mood.as_deref()), (None, Some("wink")), "the hat stays off; a slot the file said nothing about is not touched either way");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_slot_the_damaged_file_lost_comes_back_from_the_backup() {
    let dir = temp("bak-lost");
    let path = dir.join("grow.json");
    let mut d = Data { sessions: 12, imported: true, ..Data::default() };
    wear(&mut d, "beret").unwrap();
    write_good(&path, &d);
    write_good(&path, &d);
    std::fs::write(&path, r#"{"sessions":12,"imported":"x"}"#).unwrap();
    assert_eq!(load(&path).d.worn.hat.as_deref(), Some("beret"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_merge_keeps_an_unseen_reward_unseen() {
    let dir = temp("bak-unseen");
    let path = dir.join("grow.json");
    let seen_all: Vec<String> = ["beret", "wink", "celadon", "blush", "teapot"].iter().map(|s| s.to_string()).collect();
    let d = Data { sessions: 9, imported: true, seen: seen_all, ..Data::default() };
    write_good(&path, &d);
    write_good(&path, &d); // the backup says all five were seen
    std::fs::write(&path, r#"{"sessions":9,"seen":["beret","wink"],"imported":"x"}"#).unwrap(); // the file says three were not
    let l = load(&path);
    assert_eq!(l.d.seen, ["beret", "wink"], "the readable seen list is not widened by the copy");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_unreadable_start_does_not_import_and_does_not_hide_rewards() {
    let dir = temp("unreadable-import");
    let path = dir.join("grow.json");
    std::fs::create_dir_all(&path).unwrap();
    let l = start(&path, Some((9, 9)));
    assert_eq!((l.mode, l.d.imported, l.d.seen.len()), (UNREADABLE, false, 0));
    let mut mem = l.d;
    std::fs::remove_dir_all(&path).unwrap();
    std::fs::write(&path, r#"{"sessions":9,"imported":true,"seen":["beret"]}"#).unwrap();
    assert_eq!(settle(&path, &mut mem, UNREADABLE), OK);
    assert_eq!(mem.seen, ["beret"], "the pieces the file holds as new stay new");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_file_that_cannot_move_aside_is_not_replaced() {
    let dir = temp("bad-stuck");
    let (path, bad) = (dir.join("grow.json"), dir.join("grow.json.bad"));
    let damaged = r#"{"sessions":12,"imported":"x"}"#;
    std::fs::write(&path, damaged).unwrap();
    std::fs::create_dir_all(bad.join("taken")).unwrap(); // the name is taken: the rename fails
    let l = start(&path, Some((9, 9)));
    assert_eq!((l.mode, l.d.sessions), (UNREADABLE, 0));
    let mut mem = Data { sessions: 1, ..l.d };
    assert_eq!(settle(&path, &mut mem, UNREADABLE), UNREADABLE);
    assert_eq!(settle(&path, &mut mem, UNREADABLE), UNREADABLE);
    assert_eq!((mem.sessions, std::fs::read_to_string(&path).unwrap().as_str()), (1, damaged));
    std::fs::remove_dir_all(&bad).unwrap();
    assert_eq!(settle(&path, &mut mem, UNREADABLE), OK);
    assert_eq!((mem.sessions, std::fs::read_to_string(&bad).unwrap().as_str()), (13, damaged), "counted once");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_backup_is_written_through_a_temp_file() {
    let dir = temp("bak-tmp");
    let path = dir.join("grow.json");
    let d = Data { sessions: 3, imported: true, ..Data::default() };
    write_good(&path, &d);
    write_good(&path, &Data { sessions: 4, ..d });
    assert!(dir.join("grow.json.bak").exists() && !dir.join("grow.json.bak.tmp").exists() && !dir.join("grow.tmp").exists());
    let bak: Data = serde_json::from_str(&std::fs::read_to_string(dir.join("grow.json.bak")).unwrap()).unwrap();
    assert_eq!(bak.sessions, 3, "the copy is the file that was replaced");
    let _ = std::fs::remove_dir_all(&dir);
}
