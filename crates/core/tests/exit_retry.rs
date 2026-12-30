//! The exit save of the alarms is repeated: the fault goes away while the exit call runs, after its first try failed.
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
fn a_write_that_works_again_during_the_exit_is_done() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dir = temp("exit-retry");
    let block = dir.join("alarms.json.tmp");
    std::fs::create_dir(&block).unwrap();
    static FAILURES: AtomicUsize = AtomicUsize::new(0);
    let gone = block.clone();
    // The first "not saved" is from the add, the second from the first try of the exit: then the fault goes.
    let emit: mimi_core::events::Emit = std::sync::Arc::new(move |name, value| {
        if name == "alarm-save" && value["ok"] == false && FAILURES.fetch_add(1, Ordering::SeqCst) == 1 {
            let _ = std::fs::remove_dir(&gone);
        }
    });
    mimi_core::alarms::spawn(&dir, &emit);
    mimi_core::alarms::cmd::alarm_add("x".into(), mimi_core::alarms::now_ms() + 3_600_000, vec![]).unwrap();
    assert_eq!(mimi_core::flush_failed(Duration::from_millis(1500)), [""; 0]);
    assert!(has(&dir.join("alarms.json"), "\"label\": \"x\""));
    let _ = std::fs::remove_dir_all(dir);
}
