//! Reads the Windows media session (Spotify, browsers, any player that shows in the
//! Windows media flyout) and runs play/pause/skip actions on it.

pub mod cover;

use crate::events::{Emit, send};
use serde::Serialize;
use std::sync::{Mutex, mpsc::Receiver};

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

pub fn media_now() -> Option<MediaInfo> {
    LATEST.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Position and length of the song in seconds, counted from the timeline start (some players start at a time other than 0).
pub fn relative(position: f64, start: f64, end: f64) -> (f64, f64) {
    ((position - start).max(0.0), (end - start).max(0.0))
}

/// Longest time added to a stored position: a stale clock or a lost update must not run far ahead.
const MAX_ADD_SECS: f64 = 6.0 * 3600.0;

/// The real position in seconds. Players write the timeline only on play, pause and seek, so the stored
/// position is old: add the time since the update while the song plays (ticks: 100 ns since 1601).
/// Without a length (a stream) the stored position stays as it is.
pub fn extrapolate(position: f64, updated: i64, now: i64, playing: bool, duration: f64) -> f64 {
    if duration <= 0.0 {
        return position.round();
    }
    let add = if playing && now > updated { ((now - updated) as f64 / 1e7).min(MAX_ADD_SECS) } else { 0.0 };
    (position + add).min(duration).round()
}

/// The real position of the current song now, or None without a session. Runs on a blocking thread:
/// the WinRT calls wait for the system and must not hold an async worker.
#[cfg(windows)]
fn position_now() -> Option<f64> {
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Mgr;
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

    // SAFETY: plain COM init for this thread; an error means it is already initialised.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let s = Mgr::RequestAsync().ok()?.join().ok()?.GetCurrentSession().ok()?;
    let tl = s.GetTimelineProperties().ok()?;
    let secs = |t: windows::Foundation::TimeSpan| t.duration as f64 / 1e7;
    let playing = s.GetPlaybackInfo().ok()?.PlaybackStatus().ok()? == Status::Playing;
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?;
    let now = (unix.as_nanos() / 100) as i64 + 116_444_736_000_000_000;
    let updated = tl.LastUpdatedTime().map(|d| d.universal_time).unwrap_or(now);
    let start = tl.StartTime().map(secs).unwrap_or(0.0);
    let (pos, dur) = relative(tl.Position().map(secs).unwrap_or(0.0), start, tl.EndTime().map(secs).unwrap_or(0.0));
    Some(extrapolate(pos, updated, now, playing, dur))
}

/// The page asks when the card or the strip opens (main.ts keeps it to one call at a time).
pub async fn media_position() -> Option<f64> {
    #[cfg(windows)]
    {
        crate::async_runtime::spawn_blocking(position_now).await.ok().flatten()
    }
    #[cfg(not(windows))]
    None
}

#[cfg(windows)]
pub fn spawn(emit: Emit, rx: Receiver<String>) {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::{Duration, Instant};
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
        let quiet = hook!("MIMI_TEST_QUIET").is_some(); // test hook: the real player must not change a CPU measurement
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
                    if !control(&emit, &mgr, &action) {
                        last = None; // a refused seek: send the real position again
                    }
                    fast_until = Instant::now() + Duration::from_millis(2500);
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let mut now = if quiet { None } else { read(&mgr) };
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
                send(&emit, "media", &now);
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
    let secs = |t: windows::Foundation::TimeSpan| t.duration as f64 / 1e7;
    let (position, duration) = relative(tl.Position().map(secs).unwrap_or(0.0), tl.StartTime().map(secs).unwrap_or(0.0), tl.EndTime().map(secs).unwrap_or(0.0));
    Some(MediaInfo {
        title,
        artist: props.Artist().map(|a| a.to_string_lossy()).unwrap_or_default(),
        app: s.SourceAppUserModelId().map(|a| a.to_string_lossy()).unwrap_or_default(),
        playing: s.GetPlaybackInfo().ok()?.PlaybackStatus().ok()? == Status::Playing,
        position: position.round(),
        duration: duration.round(),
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
fn control(emit: &Emit, mgr: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager, action: &str) -> bool {
    let Ok(s) = mgr.GetCurrentSession() else { return true };
    // "seek:<seconds>". Some players (many web pages) refuse it: the UI then tries the Spotify Web API.
    if let Some(secs) = action.strip_prefix("seek:").and_then(|v| v.parse::<f64>().ok()) {
        if !secs.is_finite() || secs < 0.0 {
            return true;
        }
        let ticks = (secs * 1e7) as i64; // TimeSpan units of 100 ns
        let ok = s.TryChangePlaybackPositionAsync(ticks).and_then(|op| op.join()).unwrap_or(false);
        if !ok {
            send(emit, "seek-failed", &secs);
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
pub fn spawn(_emit: Emit, _rx: Receiver<String>) {}

#[cfg(test)]
mod tests {
    use super::{extrapolate, relative};

    #[test]
    fn media_events_have_the_apps_shape() {
        let (emit, seen) = crate::events::recorder();
        use super::MediaInfo;
        let m = MediaInfo { title: "t".into(), artist: "a".into(), app: "p".into(), playing: true, position: 1.0, duration: 2.0, art: String::new() };
        crate::events::send(&emit, "media", &Some(m));
        crate::events::send(&emit, "media", &None::<MediaInfo>);
        crate::events::send(&emit, "seek-failed", &12.5f64);
        assert_eq!(seen(), [r#"media {"title":"t","artist":"a","app":"p","playing":true,"position":1.0,"duration":2.0,"art":""}"#, "media null", "seek-failed 12.5"]);
    }

    const S: i64 = 10_000_000; // ticks in one second

    #[test]
    fn a_playing_song_moves_on_by_the_time_since_the_update() {
        assert_eq!(extrapolate(43.0, 1000 * S, 1000 * S + 18 * 60 * S, true, 4000.0), 1123.0);
    }

    #[test]
    fn a_paused_song_keeps_its_position_and_the_end_is_the_limit() {
        assert_eq!(extrapolate(43.0, 0, 500 * S, false, 200.0), 43.0);
        assert_eq!(extrapolate(190.0, 0, 500 * S, true, 200.0), 200.0);
        assert_eq!(extrapolate(10.0, 100 * S, 50 * S, true, 200.0), 10.0, "a clock that went back adds nothing");
    }

    #[test]
    fn without_a_length_the_stored_position_stays() {
        assert_eq!(extrapolate(10.0, 0, 5 * S, true, 0.0), 10.0);
    }

    #[test]
    fn the_added_time_has_a_limit_of_six_hours() {
        assert_eq!(extrapolate(0.0, 0, 20 * 3600 * S, true, 100_000.0), 21_600.0);
    }

    #[test]
    fn the_timeline_counts_from_its_start() {
        assert_eq!(relative(130.0, 100.0, 400.0), (30.0, 300.0));
        assert_eq!(relative(50.0, 100.0, 400.0), (0.0, 300.0), "before the start is the start");
        assert_eq!(relative(5.0, 0.0, 0.0), (5.0, 0.0));
    }
}
