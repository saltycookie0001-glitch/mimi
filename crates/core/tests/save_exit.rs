//! The exit call: it says false while a write cannot be done, and writes what waits when it can.
#![cfg(windows)]
#![allow(dead_code)]
use mimi_core::events::Emit;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Seen = Arc<Mutex<Vec<String>>>;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mimi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn recorder() -> (Emit, Seen) {
    let seen = Seen::default();
    let got = seen.clone();
    (Arc::new(move |name, v| got.lock().unwrap().push(format!("{name} {v}"))), seen)
}

/// Up to 15 s.
fn wait(what: &str, ok: impl Fn() -> bool) {
    for _ in 0..150 {
        if ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("not seen: {what}");
}

fn has(p: &Path, text: &str) -> bool {
    std::fs::read_to_string(p).is_ok_and(|t| t.contains(text))
}

#[test]
fn the_exit_save_tells_the_truth_and_writes() {
    let dir = temp("save-exit");
    std::fs::create_dir(dir.join("focus.tmp")).unwrap();
    let (emit, _) = recorder();
    mimi_core::focus::spawn(&dir, &emit);
    mimi_core::focus::focus_start(25).unwrap();
    assert!(!mimi_core::flush_data(Duration::from_millis(200)), "the write still fails");
    std::fs::remove_dir(dir.join("focus.tmp")).unwrap();
    assert_eq!(mimi_core::flush_failed(Duration::from_secs(2)), [""; 0]);
    assert!(has(&dir.join("focus.json"), "\"len_min\":25"));
    // Alarms have the same exit try.
    std::fs::create_dir(dir.join("alarms.json.tmp")).unwrap();
    mimi_core::alarms::spawn(&dir, &emit);
    mimi_core::alarms::cmd::alarm_add("x".into(), mimi_core::alarms::now_ms() + 3_600_000, vec![]).unwrap();
    assert!(!mimi_core::flush_data(Duration::from_millis(200)));
    std::fs::remove_dir(dir.join("alarms.json.tmp")).unwrap();
    assert!(mimi_core::flush_data(Duration::from_secs(2)));
    assert!(has(&dir.join("alarms.json"), "\"label\": \"x\""));
    let _ = std::fs::remove_dir_all(dir);
}
