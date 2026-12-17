//! Reads the Windows media session (Spotify, browsers, any player that shows in the
//! Windows media flyout) and runs play/pause/skip actions on it.

use serde::Serialize;
use std::sync::{mpsc::Receiver, Mutex};
use tauri::AppHandle;

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
    /// Seconds. Players report this only now and then, so the UI extrapolates.
    pub position: f64,
    pub duration: f64,
    /// Album art as a data: URL, or "" when the player gives none.
    pub art: String,
}

/// Latest state sent to the UI, so a reloaded WebView can read it at once (memory only).
static LATEST: Mutex<Option<MediaInfo>> = Mutex::new(None);

#[tauri::command]
pub fn media_now() -> Option<MediaInfo> {
    LATEST.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[cfg(windows)]
pub fn spawn(app: AppHandle, rx: Receiver<String>) {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::{Duration, Instant};
    use tauri::Emitter;
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Mgr;
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

    std::thread::spawn(move || {
        // SAFETY: called once at the start of this thread, before any WinRT call on it.
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        let mgr = match Mgr::RequestAsync().and_then(|op| op.join()) {
            Ok(m) => m,
            Err(e) => return eprintln!("mimi: media session manager unavailable: {e}"),
        };
        let mut last: Option<MediaInfo> = None;
        let mut art_key = String::new();
        let mut art = String::new();
        let mut prev_art = String::new();
        let (mut album, mut prev_album) = (String::new(), String::new());
        let mut art_checks = 0u8;
        let mut empty_ticks = 0u32;
        const ART_CHECKS: u8 = 5;
        // After a button press, read the player fast so a skip or seek shows at once.
        let mut fast_until = Instant::now();
        // The thumbnail read is slow, so it runs at most once a second (None = due now).
        let mut art_at: Option<Instant> = None;
        loop {
            let wait = if Instant::now() < fast_until { 150 } else { 1000 };
            match rx.recv_timeout(Duration::from_millis(wait)) {
                Ok(action) => {
                    if !control(&app, &mgr, &action) {
                        last = None; // a refused seek: send the real position again
                    }
                    fast_until = Instant::now() + Duration::from_millis(2500);
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let mut now = read(&mgr);
            if let Some(m) = now.as_mut() {
                // Players change the title first and the thumbnail a moment later, so after a
                // track change read it every tick for a few seconds. While it still equals the
                // previous track's picture, show none (a same-album picture is accepted at the end).
                // ponytail: 5 fast reads, then one read every 10 s while there is still no picture.
                // Upgrade: listen to the session's MediaPropertiesChanged event instead of polling.
                let key = format!("{}\u{1f}{}", m.title, m.artist);
                if key != art_key {
                    if !art.is_empty() {
                        prev_art = std::mem::take(&mut art);
                        prev_album = std::mem::take(&mut album);
                    }
                    art_key = key;
                    art_checks = ART_CHECKS;
                    empty_ticks = 0;
                    art_at = None;
                }
                let art_due = art_at.is_none_or(|t| t.elapsed() >= Duration::from_millis(950));
                if art_due && art_checks == 0 && art.is_empty() {
                    art_at = Some(Instant::now());
                    empty_ticks += 1;
                    if empty_ticks.is_multiple_of(10) {
                        art_checks = 1; // a player that sends its thumbnail late
                    }
                }
                if art_due && art_checks > 0 {
                    art_at = Some(Instant::now());
                    art_checks -= 1;
                    let (alb, got) = read_art(&mgr).unwrap_or_default();
                    // Read on every check and keep the newest picture: after quick skips the
                    // first reads can still be an older track's picture. The same picture as the
                    // last track counts only for the same album, or at the last check.
                    let same_album = !alb.is_empty() && alb == prev_album;
                    if !got.is_empty() && (got != prev_art || same_album || art_checks == 0) {
                        art = got;
                        album = alb;
                    }
                }
                m.art = art.clone();
            }
            if now != last {
                crate::stats::feed(&now);
                LATEST.lock().unwrap_or_else(|e| e.into_inner()).clone_from(&now);
                let _ = app.emit("media", &now);
                last = now;
            }
        }
    });
}

#[cfg(windows)]
fn read(mgr: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager) -> Option<MediaInfo> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;

    let s = mgr.GetCurrentSession().ok()?;
    let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let title = props.Title().ok()?.to_string_lossy();
    if title.is_empty() {
        return None;
    }
    let tl = s.GetTimelineProperties().ok()?;
    let secs = |t: windows::Foundation::TimeSpan| (t.duration as f64 / 1e7).round();
    Some(MediaInfo {
        title,
        artist: props.Artist().map(|a| a.to_string_lossy()).unwrap_or_default(),
        app: s.SourceAppUserModelId().map(|a| a.to_string_lossy()).unwrap_or_default(),
        playing: s.GetPlaybackInfo().ok()?.PlaybackStatus().ok()? == Status::Playing,
        position: tl.Position().map(secs).unwrap_or(0.0),
        duration: tl.EndTime().map(secs).unwrap_or(0.0),
        art: String::new(),
    })
}

/// Reads the current track's album name and thumbnail (Spotify gives the album cover) as a data: URL.
#[cfg(windows)]
fn read_art(mgr: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager) -> Option<(String, String)> {
    use windows::Storage::Streams::DataReader;

    let props = mgr.GetCurrentSession().ok()?.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let album = props.AlbumTitle().map(|a| a.to_string_lossy()).unwrap_or_default();
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 || size > 4_000_000 {
        return None;
    }
    let mime = stream.ContentType().map(|c| c.to_string_lossy()).unwrap_or_default();
    let mime = if mime.starts_with("image/") { mime } else { "image/jpeg".into() };
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let got = reader.LoadAsync(size).ok()?.join().ok()?;
    let mut buf = vec![0u8; got as usize];
    reader.ReadBytes(&mut buf).ok()?;
    Some((album, format!("data:{mime};base64,{}", base64(&buf))))
}

/// Plain base64; too small to justify a dependency.
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

#[cfg(windows)]
/// Returns false when a seek failed, so the loop sends the real position to the UI again.
fn control(app: &AppHandle, mgr: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager, action: &str) -> bool {
    use tauri::Emitter;
    let Ok(s) = mgr.GetCurrentSession() else { return true };
    // "seek:<seconds>". Some players (many web pages) refuse it: the UI then tries the Spotify Web API.
    if let Some(secs) = action.strip_prefix("seek:").and_then(|v| v.parse::<f64>().ok()) {
        if !secs.is_finite() || secs < 0.0 {
            return true;
        }
        let ticks = (secs * 1e7) as i64; // TimeSpan units of 100 ns
        let ok = s.TryChangePlaybackPositionAsync(ticks).and_then(|op| op.join()).unwrap_or(false);
        if !ok {
            let _ = app.emit("seek-failed", secs);
        }
        return ok;
    }
    let op = match action {
        "toggle" => s.TryTogglePlayPauseAsync(),
        "pause" => s.TryPauseAsync(),
        "next" => s.TrySkipNextAsync(),
        "prev" => s.TrySkipPreviousAsync(),
        _ => return true,
    };
    if let Ok(op) = op {
        let _ = op.join();
    }
    true
}

#[cfg(not(windows))]
pub fn spawn(_app: AppHandle, _rx: Receiver<String>) {}
