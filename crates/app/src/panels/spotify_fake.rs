//! Made-up data for test runs (MIMI_MUSIC_FAKE=<scene>). Scenes: nap, card, long, nocover, lyrics, spotify, player,
//! queue, playlists, devices, empty, offline, expired, choice, wait, steps.

use super::state::{Media, View};
use serde_json::{Value, json};

const LONG: &str = "Everything In Its Right Place (Extended Anniversary Remaster) and Other Very Long Words";

const DOT: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";

/// The media session and the page of a scene.
pub fn scene(name: &str) -> (Option<Media>, bool, Option<View>) {
    let playing = !matches!(name, "nap" | "listened" | "choice" | "wait" | "steps" | "expired");
    let spotify = matches!(name, "spotify" | "queue" | "playlists" | "devices" | "empty" | "offline" | "player");
    let media = playing.then(|| Media {
        title: match name {
            "long" => LONG,
            "cyrillic" => "Очень длинное название песни о далёких огнях",
            _ => "Weightless",
        }
        .into(),
        artist: if name == "long" { LONG } else { "Marconi Union" }.into(),
        app: if spotify { "Spotify.exe" } else { "msedge.exe" }.into(),
        playing: true,
        position: 72.0,
        duration: 214.0,
        // One pixel, as a player's picture: the strip decodes it.
        art: if name == "cyrillic" { DOT } else { "" }.into(),
    });
    let view = match name {
        "choice" | "expired" => Some(View::Choice),
        "wait" => Some(View::Wait),
        "steps" => Some(View::Steps),
        "nap" | "card" | "long" | "cyrillic" | "nocover" | "lyrics" | "spotify" => Some(View::Card),
        _ => None,
    };
    let connected = matches!(name, "player" | "queue" | "playlists" | "devices" | "empty" | "offline" | "spotify");
    (media, connected, view)
}

/// The list tab that a scene opens.
pub fn open_tab(name: &str) -> Option<usize> {
    match name {
        "queue" | "empty" | "offline" => Some(0),
        "playlists" => Some(1),
        "devices" => Some(2),
        _ => None,
    }
}

pub fn lyrics(name: &str) -> Option<String> {
    (name == "lyrics").then(|| "[00:05.00] We are free in the quiet of the evening\n[01:00.00] And the lights go slowly down over the city\n[02:00.00] Again".into())
}

pub fn api(name: &str, method: &str, path: &str) -> Result<Value, String> {
    if name == "offline" {
        return Err("error sending request for url (fake)".into());
    }
    if method != "GET" {
        return Ok(Value::Null);
    }
    let art = json!([{"url": "https://fake.invalid/a"}]);
    let song = |n: &str, a: &str| json!({"type": "track", "uri": "spotify:track:fake", "name": n, "duration_ms": 214_000, "artists": [{"name": a}], "album": {"images": art}});
    if name == "empty" && path != "/me/player" {
        return Ok(json!({}));
    }
    Ok(match path {
        "/me/player" => {
            json!({"is_playing": true, "progress_ms": 72_000, "shuffle_state": true, "repeat_state": "off", "device": {"is_active": true, "type": "Computer"}, "item": song("Weightless", "Marconi Union")})
        }
        "/me/player/queue" => json!({"queue": [song("Intro", "The xx"), song(LONG, LONG), song("Teardrop", "Massive Attack"), song("Porcelain", "Moby")]}),
        "/me/player/devices" => {
            json!({"devices": [{"id": "1", "name": "DESKTOP", "type": "Computer", "is_active": true}, {"id": "2", "name": "Kitchen speaker", "type": "Speaker"}, {"id": "3", "name": "Phone", "type": "Smartphone"}]})
        }
        p if p.starts_with("/me/playlists") => {
            json!({"items": [{"name": "Focus", "uri": "spotify:playlist:1", "items": {"total": 42}, "images": art}, {"name": LONG, "uri": "spotify:playlist:2", "tracks": {"total": 2}}, {"name": "Evening", "uri": "spotify:playlist:3"}]})
        }
        p if p.starts_with("/me/library/contains") => json!([true]),
        _ => Value::Null,
    })
}

/// A square picture with round corners, made here: no file and no network.
pub fn picture(side: u32, radius: u32) -> Vec<u8> {
    let mut png = Vec::new();
    let art = image::RgbImage::from_fn(side, side, |x, y| {
        let (fx, fy) = (x * 255 / side, y * 255 / side);
        image::Rgb([200, (60 + fy / 2) as u8, (80 + fx / 2) as u8])
    });
    let _ = art.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
    mimi_core::media::cover::square(&png, side, radius).unwrap_or_default()
}
