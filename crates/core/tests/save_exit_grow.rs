//! Exit while grow.json is held: the file is not written over and the call says false. After the release the sessions
//! counted meanwhile join the file.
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
fn exit_while_the_kiln_file_is_held() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = temp("save-exit-grow");
    let p = dir.join("grow.json");
    let old = r#"{"v":1,"sessions":100,"imported":true}"#;
    std::fs::write(&p, old).unwrap();
    let lock = std::fs::OpenOptions::new().read(true).share_mode(2).open(&p).unwrap(); // others may write, but not read
    let (emit, seen) = recorder();
    mimi_core::focus::spawn(&dir, &emit);
    mimi_core::grow::bump(&emit);
    assert!(!mimi_core::flush_data(Duration::from_millis(200)));
    let warned = |ok: bool| seen.lock().unwrap().iter().any(|e| *e == format!("grow-save {{\"ok\":{ok}}}"));
    wait("the save warning", || warned(false));
    // The other program lets go while the exit call is already trying.
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300)); // the injected fault
        drop(lock);
    });
    assert_eq!(mimi_core::flush_failed(Duration::from_millis(1500)), [""; 0]);
    release.join().unwrap();
    wait("the warning is over", || warned(true));
    wait("101 sessions", || has(&p, "\"sessions\":101"));
    let _ = std::fs::remove_dir_all(dir);
}
