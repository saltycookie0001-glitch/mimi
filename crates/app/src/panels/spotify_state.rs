//! The rules of the music panel, with no window, network or player (mimi-1.2: spotify-choice.ts, music.ts, mediacard.ts, sleep.ts).

use serde_json::Value;

/// The Windows media session, as the core's "media" event gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    pub art: String,
}

/// What Spotify says plays now (GET /me/player).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Remote {
    pub title: String,
    pub sub: String,
    pub art: String,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
}

/// The pages of the panel; the numbers are SpotifyData.view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum View {
    #[default]
    Card = 0,
    Player = 1,
    Choice = 2,
    Wait = 3,
    Steps = 4,
}

/// The second line of a list row.
#[derive(Clone, Debug, PartialEq)]
pub enum Sub {
    Text(String),
    Songs(u64),
    Playlist,
    PlayingHere,
    Device(String),
}

/// What a click on a list row does.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Playlist(String),
    Device(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub title: String,
    pub sub: Sub,
    pub thumb: String,
    pub target: Option<Target>,
    pub active: bool,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

pub fn media_from(v: &Value) -> Option<Media> {
    v.as_object()?;
    Some(Media {
        title: text(&v["title"]),
        artist: text(&v["artist"]),
        app: text(&v["app"]),
        playing: v["playing"].as_bool().unwrap_or(false),
        position: v["position"].as_f64().unwrap_or(0.0),
        duration: v["duration"].as_f64().unwrap_or(0.0),
        art: text(&v["art"]),
    })
}

/// The song of a session; empty for none.
pub fn track_key(m: Option<&Media>) -> String {
    m.map(|m| format!("{}\u{1f}{}", m.title, m.artist)).unwrap_or_default()
}

/// Only the desktop app names itself. A browser session reports the browser, so it is never called Spotify.
pub fn is_spotify_app(m: Option<&Media>) -> bool {
    m.is_some_and(|m| m.app.to_lowercase().contains("spotify"))
}

/// What the panel opens on: the player with a key connection, else the music card. The choice shows only on request.
pub fn tile_target(connected: bool) -> View {
    if connected { View::Player } else { View::Card }
}

/// On the choice and while waiting: did a session start to play since the page opened? A new song or app also counts.
fn arrived(base: Option<&Media>, now: &Media) -> bool {
    now.playing && base.is_none_or(|b| !b.playing || b.title != now.title || b.artist != now.artist || b.app != now.app)
}

/// One media update while waiting. A session that does not play becomes the new baseline; true: the wait is over.
pub fn wait_step(base: &mut Option<Media>, m: Option<&Media>) -> bool {
    match m {
        Some(m) if m.playing => arrived(base.as_ref(), m),
        other => {
            *base = other.cloned();
            false
        }
    }
}

/// A session that may end the wait of a closed Mimi: the Spotify app or a known browser.
pub fn bg_source(app: &str) -> bool {
    let app = app.to_lowercase();
    let known = ["spotify", "chrome", "msedge", "edge", "firefox", "brave", "opera", "vivaldi", "yandex", "browser", "thebrowser", "308046b0af4a39cb"];
    known.iter().any(|k| app.contains(k)) || app.split(|c: char| !c.is_alphanumeric()).any(|w| w == "arc")
}

/// The player's name on the source chip.
#[derive(Debug, PartialEq)]
pub enum Source {
    Spotify,
    Browser,
    Other(String),
    Unknown,
}

pub fn source(app: &str) -> Source {
    let low = app.to_lowercase();
    if low.contains("spotify") {
        return Source::Spotify;
    }
    // Another client: it is not the Spotify app.
    if low.contains("spotifast") {
        return Source::Other("Spotifast".to_owned());
    }
    if ["chrome", "msedge", "firefox", "opera"].iter().any(|b| low.contains(b)) {
        return Source::Browser;
    }
    let name = if low.ends_with(".exe") { &app[..app.len() - 4] } else { app };
    match name.split(['!', '.', '_']).next().unwrap_or_default() {
        "" => Source::Unknown,
        first => Source::Other(first.to_owned()),
    }
}

/// 00:00 (mimi-1.2 time-util.ts).
pub fn fmt_time(secs: f64) -> String {
    let s = if secs.is_finite() { secs.max(0.0) as u64 } else { 0 };
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// Players report the position only now and then: move it on by the time since then.
pub fn position(reported: f64, playing: bool, elapsed: f64, duration: f64) -> f64 {
    let at = reported + if playing { elapsed.max(0.0) } else { 0.0 };
    if duration > 0.0 { at.min(duration) } else { at }
}

/// "[mm:ss.xx] line" rows, sorted by time.
pub fn parse_lrc(lrc: &str) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    for raw in lrc.lines() {
        let (mut times, mut line, mut rest) = (Vec::new(), String::new(), raw);
        while let Some(open) = rest.find('[') {
            let Some(len) = rest[open..].find(']') else { break };
            line.push_str(&rest[..open]);
            let tag = &rest[open + 1..open + len];
            if let Some((m, s)) = tag.split_once(':')
                && let (Ok(m), Ok(s)) = (m.parse::<u32>(), s.parse::<f64>())
                && s.is_finite()
            {
                times.push(f64::from(m) * 60.0 + s);
            }
            rest = &rest[open + len + 1..];
        }
        line.push_str(rest);
        out.extend(times.into_iter().map(|t| (t, line.trim().to_owned())));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// The line is shown a quarter second early.
pub const LYRIC_LEAD: f64 = 0.25;

/// The line that is sung at `pos`, None before the first.
pub fn lyric_at(lines: &[(f64, String)], pos: f64) -> Option<usize> {
    lines.partition_point(|l| l.0 <= pos + LYRIC_LEAD).checked_sub(1)
}

/// When the card must draw again: at the next second of the position, or at the next lyric line if that is sooner.
pub fn next_tick_ms(pos: f64, next_line: Option<f64>) -> i32 {
    let second = 1.0 - pos.fract();
    let line = next_line.map_or(second, |t| (t - LYRIC_LEAD - pos).max(0.0));
    ((second.min(line) * 1000.0).ceil() as i32 + 10).clamp(100, 1010)
}

/// The same song in Spotify and in the media session: equal, or one is a long start of the other.
pub fn same_track(a: &str, b: &str) -> bool {
    let (x, y) = (a.to_lowercase(), b.to_lowercase());
    let (x, y) = (x.trim(), y.trim());
    !x.is_empty() && !y.is_empty() && (x == y || (x.chars().count().min(y.chars().count()) >= 8 && (x.starts_with(y) || y.starts_with(x))))
}

/// The repeat states, in the order of the key: off, the list, one song.
pub const REPEAT: [&str; 3] = ["off", "context", "track"];

pub fn repeat_index(state: &str) -> usize {
    REPEAT.iter().position(|r| *r == state).unwrap_or(0)
}

const SLEEP_STEPS: [u32; 3] = [15, 30, 60];

pub fn minutes_left(ends_ms: i64, now_ms: i64) -> u32 {
    if ends_ms == 0 { 0 } else { ((ends_ms - now_ms).max(0) as u64).div_ceil(60_000) as u32 }
}

/// The minutes that a click on the moon sets, from the step that was picked: off, 15, 30, 60, off.
pub fn sleep_next(picked: u32, left: u32) -> u32 {
    if left == 0 {
        return SLEEP_STEPS[0];
    }
    // After a restart the picked step is unknown: take the smallest one that holds the time left.
    let step = if SLEEP_STEPS.contains(&picked) && picked >= left { picked } else { SLEEP_STEPS.into_iter().find(|s| *s >= left).unwrap_or(60) };
    SLEEP_STEPS.into_iter().find(|s| *s > step).unwrap_or(0)
}

/// Russian has forms for 2-4 and 5-20: 0 one, 1 few, 2 many. `lang`: 0 EN, 1 RU, 2 AZ.
pub fn plural(lang: i32, n: u64) -> usize {
    match lang {
        1 if n % 10 == 1 && n % 100 != 11 => 0,
        1 if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) => 1,
        1 => 2,
        _ if n == 1 => 0,
        _ => 2,
    }
}

fn artists(t: &Value) -> String {
    let list = match t["artists"].as_array() {
        Some(a) => a.iter().collect(),
        None => t.get("show").into_iter().collect::<Vec<_>>(),
    };
    list.iter().filter_map(|a| a["name"].as_str()).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", ")
}

/// A picture of a list of Spotify pictures; only https.
fn picture(images: &Value, pick: impl Fn(&[Value]) -> Option<&Value>) -> String {
    let url = images.as_array().and_then(|a| pick(a)).map(|i| text(&i["url"])).unwrap_or_default();
    if url.starts_with("https://") { url } else { String::new() }
}

fn images_of(t: &Value) -> &Value {
    if t["album"]["images"].is_array() { &t["album"]["images"] } else { &t["images"] }
}

pub fn remote_from(p: &Value) -> Option<Remote> {
    let t = &p["item"];
    t.as_object()?;
    Some(Remote {
        title: text(&t["name"]),
        sub: artists(t),
        art: picture(images_of(t), |a| a.get(1).or(a.first())),
        playing: p["is_playing"].as_bool().unwrap_or(false),
        position: p["progress_ms"].as_f64().unwrap_or(0.0) / 1000.0,
        duration: t["duration_ms"].as_f64().unwrap_or(0.0) / 1000.0,
    })
}

pub fn queue_items(q: &Value) -> Vec<Item> {
    let list = q["queue"].as_array().map_or(&[][..], Vec::as_slice);
    list.iter().take(12).map(|t| Item { title: text(&t["name"]), sub: Sub::Text(artists(t)), thumb: picture(images_of(t), |a| a.last()), target: None, active: false }).collect()
}

pub fn playlist_items(r: &Value) -> Vec<Item> {
    let list = r["items"].as_array().map_or(&[][..], Vec::as_slice);
    let row = |p: &Value| {
        let uri = p["uri"].as_str().filter(|u| !u.is_empty())?.to_owned();
        let songs = p["items"]["total"].as_u64().or_else(|| p["tracks"]["total"].as_u64());
        let sub = songs.map_or(Sub::Playlist, Sub::Songs);
        Some(Item { title: text(&p["name"]), sub, thumb: picture(&p["images"], |a| a.last()), target: Some(Target::Playlist(uri)), active: false })
    };
    list.iter().filter_map(row).collect()
}

pub fn device_items(r: &Value) -> Vec<Item> {
    let list = r["devices"].as_array().map_or(&[][..], Vec::as_slice);
    let row = |d: &Value| {
        let id = d["id"].as_str().filter(|i| !i.is_empty())?.to_owned();
        let active = d["is_active"].as_bool().unwrap_or(false);
        let sub = if active { Sub::PlayingHere } else { Sub::Device(text(&d["type"])) };
        Some(Item { title: text(&d["name"]), sub, thumb: String::new(), target: Some(Target::Device(id)), active })
    };
    list.iter().filter_map(row).collect()
}

/// An error of the core or of Spotify, as a word of the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    Offline,
    Setup,
    Timeout,
    ClientId,
    LoginOpen,
    NotConnected,
    Expired,
    LoginFailed,
    Browser,
    /// The consent page was refused; Spotify's code.
    Denied(String),
    FileHeld,
    PortBusy,
    /// Spotify's own text.
    Other(String),
}

pub fn fault(error: &str) -> Fault {
    match error {
        "Set up Spotify in Mimi first." => Fault::Setup,
        "Spotify login timed out." => Fault::Timeout,
        "Login is already open in your browser." => Fault::LoginOpen,
        "Spotify is not connected." => Fault::NotConnected,
        "Spotify login expired. Connect again." => Fault::Expired,
        "Spotify login failed." => Fault::LoginFailed,
        "Could not open the browser." => Fault::Browser,
        e if e.starts_with("A Client ID has") => Fault::ClientId,
        e if e.starts_with("Spotify login was not allowed (") => Fault::Denied(e.split(['(', ')']).nth(1).unwrap_or_default().to_owned()),
        e if e.starts_with("The Spotify settings file could not") => Fault::FileHeld,
        e if e.starts_with("Port ") => Fault::PortBusy,
        e if e.starts_with("error sending request") => Fault::Offline,
        // A token reply carries the server's text: it stays out of the window.
        e if e.starts_with("token ") => Fault::LoginFailed,
        e => Fault::Other(e.chars().take(80).collect()),
    }
}

#[cfg(test)]
#[path = "spotify_tests.rs"]
mod tests;
