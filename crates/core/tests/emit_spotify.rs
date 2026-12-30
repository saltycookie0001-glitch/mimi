//! The Spotify events and fixed pages, in a temp folder. The login stops before the browser and the network.

use mimi_core::events::Emit;
use mimi_core::host::{Open, Opener};
use mimi_core::spotify;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn spotify_events_and_fixed_pages() {
    let dir = std::env::temp_dir().join(format!("mimi-spotify-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let emit: Emit = Arc::new(move |name, v| log.lock().unwrap().push(format!("{name} {v}")));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let w = asked.clone();
    let open: Opener = Arc::new(move |what| {
        w.lock().unwrap().push(what);
        Ok(())
    });
    spotify::init(&dir, &emit);
    let setup = mimi_core::async_runtime::block_on(spotify::spotify_login(&open));
    assert_eq!(setup, Err("Set up Spotify in Mimi first.".into()));
    assert!(asked.lock().unwrap().is_empty(), "no page without a Client ID");
    assert!(spotify::spotify_set_client("short".into()).is_err());
    spotify::spotify_set_client("0123456789abcdef0123456789abcdef".into()).unwrap();
    spotify::logout().unwrap();
    assert!(mimi_core::events::flush(Duration::from_secs(10)));
    assert_eq!(
        *seen.lock().unwrap(),
        [
            "spotify-setup null",
            r#"spotify-status {"configured":false,"connected":false}"#,
            r#"spotify-status {"configured":true,"connected":false}"#,
            r#"spotify-status {"configured":true,"connected":false}"#,
        ]
    );
    spotify::spotify_dashboard(&open).unwrap();
    spotify::spotify_web_open(&open).unwrap();
    assert_eq!(*asked.lock().unwrap(), ["https://developer.spotify.com/dashboard", "https://open.spotify.com/"].map(|u| Open::Url(u.into())));
    assert!(dir.join("spotify.json").is_file());
    let _ = std::fs::remove_dir_all(dir);
}
