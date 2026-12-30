//! A stats.json that cannot be written: the host hears it and the write is tried again.
#![cfg(windows)]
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
fn a_failed_stats_save_is_told_and_retried() {
    let dir = temp("save-stats");
    std::fs::create_dir(dir.join("stats.tmp")).unwrap();
    let (emit, seen) = recorder();
    mimi_core::focus::spawn(&dir, &emit); // gives the core the host's callback, as the app does
    mimi_core::stats::spawn(&dir);
    mimi_core::stats::stats_ack("greet".into());
    wait("stats-save false", || seen.lock().unwrap().iter().any(|e| e == r#"stats-save {"ok":false}"#));
    std::fs::remove_dir(dir.join("stats.tmp")).unwrap();
    wait("stats.json", || has(&dir.join("stats.json"), "\"last_greet\":\"2"));
    let _ = std::fs::remove_dir_all(dir);
}
