//! stats.json held at the start: it is not written over, and the first change says that it lives in memory only.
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
fn a_held_stats_file_is_said() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = temp("stats-held");
    let p = dir.join("stats.json");
    std::fs::write(&p, "{}").unwrap();
    let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap();
    let (emit, seen) = recorder();
    mimi_core::focus::spawn(&dir, &emit); // gives the core the host callback
    mimi_core::stats::spawn(&dir);
    mimi_core::stats::stats_ack("greet".into());
    wait("the save warning", || seen.lock().unwrap().iter().any(|e| e == "stats-save {\"ok\":false}"));
    assert_eq!(std::fs::read(&p).ok(), None, "still held");
    drop(lock);
    // The counting thread looks again: the change is written, and the warning is over.
    wait("the warning is over", || seen.lock().unwrap().iter().any(|e| e == "stats-save {\"ok\":true}"));
    assert!(has(&p, "\"last_greet\":\"2"));
    let _ = std::fs::remove_dir_all(dir);
}
