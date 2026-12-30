//! alarms.json that another program holds at the start: nothing is written until it can be read, then both lists are kept.
#![cfg(windows)]

use mimi_core::alarms::{self, cmd};
use mimi_core::events::Emit;
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::sync::Arc;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_locked_file_is_not_overwritten() {
    let dir = temp("alarms-locked");
    let path = dir.join("alarms.json");
    let old = r#"{"alarms":[{"id":"a","label":"Old","at":4102444800000}]}"#;
    std::fs::write(&path, old).unwrap();
    let mut lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    let emit: Emit = Arc::new(|_, _| {});
    alarms::spawn(&dir, &emit);
    cmd::alarm_add("While locked".into(), 4_102_444_800_000, vec![]).unwrap();
    let mut held = String::new();
    lock.read_to_string(&mut held).unwrap();
    assert_eq!(held, old, "nothing was written over the locked file");
    drop(lock);
    cmd::alarm_add("New".into(), 4_102_444_800_000, vec![]).unwrap();
    let saved = std::fs::read_to_string(&path).unwrap();
    for label in ["Old", "While locked", "New"] {
        assert!(saved.contains(&format!("\"{label}\"")), "{label} is in the file: {saved}");
    }
    assert!(!dir.join("alarms.json.bak").exists(), "a good file is not a damaged file");
    let _ = std::fs::remove_dir_all(dir);
}
