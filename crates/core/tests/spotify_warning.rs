//! spotify.json that cannot be written: the host is told that the change is only in memory, and told again when it is
//! in the file.
#![cfg(windows)]

use mimi_core::events::Emit;
use mimi_core::spotify;
use std::os::windows::fs::OpenOptionsExt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn a_change_that_waits_is_said() {
    let dir = std::env::temp_dir().join(format!("mimi-spotify-warning-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("spotify.json");
    std::fs::write(&p, r#"{"client_id":"0123456789abcdef0123456789abcdef","refresh_token":""}"#).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let got = seen.clone();
    let emit: Emit = Arc::new(move |name, v| got.lock().unwrap().push(format!("{name} {v}")));
    spotify::init(&dir, &emit);
    let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(&p).unwrap(); // readable, not replaceable
    spotify::spotify_set_client("f".repeat(32)).unwrap();
    let wait = |ok: bool| {
        for _ in 0..150 {
            if seen.lock().unwrap().iter().any(|e| *e == format!("spotify-save {{\"ok\":{ok}}}")) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("not seen: spotify-save {ok}");
    };
    wait(false);
    drop(lock);
    wait(true);
    let _ = std::fs::remove_dir_all(&dir);
}
