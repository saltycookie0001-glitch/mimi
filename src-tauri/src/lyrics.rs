//! Time-synced lyrics from LRCLIB (https://lrclib.net): free, no account, no key.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    // LRCLIB asks clients to name themselves; no personal data goes in here.
    reqwest::Client::builder()
        .user_agent("Mimi/0.1 (desktop island app)")
        .timeout(std::time::Duration::from_secs(8))
        .build().unwrap_or_default()
});
// ponytail: a per-run cache, cleared when it reaches 500 songs. Upgrade: LRU or a disk cache.
static CACHE: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(Default::default);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hit {
    duration: Option<f64>,
    synced_lyrics: Option<String>,
}

/// Returns LRC text ("[mm:ss.xx] line" per line) or None when nothing is found.
#[tauri::command]
pub async fn lyrics(artist: String, title: String, duration: f64) -> Result<Option<String>, String> {
    // Privacy: only look up things that look like songs, so video and podcast titles stay local.
    if artist.trim().is_empty() || !(30.0..=900.0).contains(&duration) {
        return Ok(None);
    }
    let key = format!("{artist}\u{1f}{title}");
    if let Some(hit) = CACHE.lock().unwrap().get(&key) {
        return Ok(hit.clone());
    }
    let url = format!(
        "https://lrclib.net/api/search?track_name={}&artist_name={}",
        crate::spotify::enc(&title),
        crate::spotify::enc(&artist)
    );
    let r = HTTP.get(url).send().await.map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        return Err(format!("lyrics service error {}", r.status().as_u16()));
    }
    let hits: Vec<Hit> = r.json().await.map_err(|e| e.to_string())?;
    // Pick the synced version whose length is closest to the playing song.
    let best = hits
        .into_iter()
        .filter(|h| h.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty()))
        .min_by_key(|h| (h.duration.unwrap_or(0.0) - duration).abs() as i64)
        .filter(|h| duration <= 0.0 || (h.duration.unwrap_or(duration) - duration).abs() < 8.0)
        .and_then(|h| h.synced_lyrics);
    let mut cache = CACHE.lock().unwrap();
    if cache.len() >= 500 {
        cache.clear(); // bounded memory
    }
    cache.insert(key, best.clone());
    Ok(best)
}
