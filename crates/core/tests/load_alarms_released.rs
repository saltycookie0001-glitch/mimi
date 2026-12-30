//! alarms.json is free again after the start: its alarms come back with no command from the page.
#![cfg(windows)]

use mimi_core::alarms::{self, cmd};
use mimi_core::events::Emit;
use std::os::windows::fs::OpenOptionsExt;
use std::sync::Arc;
use std::time::Duration;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_released_file_is_loaded_by_the_clock() {
    let dir = temp("alarms-released");
    let path = dir.join("alarms.json");
    std::fs::write(&path, r#"{"alarms":[{"id":"a","label":"Old","at":4102444800000}]}"#).unwrap();
    let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    let emit: Emit = Arc::new(|_, _| {});
    alarms::spawn(&dir, &emit);
    assert!(cmd::alarms_list().is_empty());
    drop(lock);
    for _ in 0..80 {
        if !cmd::alarms_list().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(cmd::alarms_list()[0].label, "Old");
    let _ = std::fs::remove_dir_all(dir);
}
