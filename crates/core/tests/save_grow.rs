//! A grow.json that cannot be written: the host hears it, the change stays, the write is tried again.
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
fn a_failed_kiln_save_is_told_and_retried() {
    let dir = temp("save-grow");
    std::fs::write(dir.join("grow.json"), r#"{"v":1,"sessions":100,"imported":true,"welcome":true}"#).unwrap();
    std::fs::create_dir(dir.join("grow.tmp")).unwrap();
    let (emit, seen) = recorder();
    mimi_core::focus::spawn(&dir, &emit);
    mimi_core::grow::grow_welcome_done();
    wait("grow-save false", || seen.lock().unwrap().iter().any(|e| e == r#"grow-save {"ok":false}"#));
    std::fs::remove_dir(dir.join("grow.tmp")).unwrap();
    wait("grow.json", || has(&dir.join("grow.json"), "\"welcome\":false"));
    let _ = std::fs::remove_dir_all(dir);
}
