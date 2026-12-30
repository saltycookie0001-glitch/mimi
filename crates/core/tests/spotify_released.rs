//! spotify.json held: the status says "not connected", and the host hears the true one after the release.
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
fn a_released_spotify_file_is_told() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = temp("spotify-released");
    let p = dir.join("spotify.json");
    std::fs::write(&p, r#"{"client_id":"0123456789abcdef0123456789abcdef","refresh_token":"keep-this"}"#).unwrap();
    let (emit, seen) = recorder();
    mimi_core::spotify::init(&dir, &emit);
    let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&p).unwrap();
    let _ = mimi_core::spotify::spotify_status();
    drop(lock);
    wait("spotify-status connected", || seen.lock().unwrap().iter().any(|e| e.starts_with("spotify-status") && e.contains("\"connected\":true")));
    assert!(has(&p, "keep-this"));
    let _ = std::fs::remove_dir_all(dir);
}
