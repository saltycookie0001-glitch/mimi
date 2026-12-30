//! "Reset streak" while focus.json is held must not be undone when the file is read again.
#![cfg(windows)]

use mimi_core::events::Emit;
use mimi_core::focus;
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
fn a_reset_while_locked_stays_a_reset() {
    let dir = temp("a_reset_while_locked_stays_a_reset");
    let path = dir.join("focus.json");
    let old = r#"{"end_at":null,"len_min":25,"days":[{"date":"2026-01-01","done":3}],"best":7}"#;
    std::fs::write(&path, old).unwrap();
    let mut lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    let emit: Emit = Arc::new(|_, _| {});
    focus::spawn(&dir, &emit);
    focus::focus_reset();
    let mut held = String::new();
    lock.read_to_string(&mut held).unwrap();
    assert_eq!(held, old);
    drop(lock);
    focus::focus_start(1).unwrap();
    assert!(mimi_core::flush_data(std::time::Duration::from_secs(2))); // the command's write runs on its own thread
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(!saved.contains("2026-01-01") && saved.contains(r#""best":0"#), "{saved}");
    assert!(!dir.join("focus.json.bak").exists());
    let _ = std::fs::remove_dir_all(dir);
}
