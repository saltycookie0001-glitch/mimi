//! grow.json held at start: what was counted meanwhile is written after the release, with no new command.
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
fn a_released_kiln_file_is_written_by_the_clock() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = temp("save-grow-released");
    let p = dir.join("grow.json");
    std::fs::write(&p, r#"{"v":1,"sessions":100,"imported":true}"#).unwrap();
    let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap();
    let (emit, _) = recorder();
    mimi_core::focus::spawn(&dir, &emit);
    mimi_core::grow::bump(&emit);
    drop(lock);
    wait("101 sessions", || has(&p, "\"sessions\":101"));
    let _ = std::fs::remove_dir_all(dir);
}
