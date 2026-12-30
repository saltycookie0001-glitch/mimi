//! spotify.json that cannot be read is not an empty file: nothing is saved over it, so the token stays.
#![cfg(windows)]

use mimi_core::events::Emit;
use mimi_core::spotify;
use std::os::windows::fs::OpenOptionsExt;
use std::sync::Arc;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hold(p: &std::path::Path, share: u32) -> std::fs::File {
    std::fs::OpenOptions::new().read(true).share_mode(share).open(p).unwrap()
}

fn emit() -> Emit {
    Arc::new(|_, _| {})
}

#[test]
fn a_locked_file_keeps_the_token() {
    let dir = temp("spotify-locked");
    let p = dir.join("spotify.json");
    let good = r#"{"client_id":"0123456789abcdef0123456789abcdef","refresh_token":"keep-this"}"#;
    std::fs::write(&p, good).unwrap();
    spotify::init(&dir, &emit());
    let lock = hold(&p, 2); // others may write, but not read
    assert!(spotify::logout().is_err());
    assert!(spotify::spotify_set_client("ffffffffffffffffffffffffffffffff".into()).is_err());
    drop(lock);
    assert_eq!(std::fs::read_to_string(&p).unwrap(), good);
    assert!(spotify::is_connected());
    // A damaged file is kept as .bak before it is replaced.
    std::fs::write(&p, "{broken").unwrap();
    spotify::spotify_set_client("ffffffffffffffffffffffffffffffff".into()).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("spotify.json.bak")).unwrap(), "{broken");
    let _ = std::fs::remove_dir_all(dir);
}
