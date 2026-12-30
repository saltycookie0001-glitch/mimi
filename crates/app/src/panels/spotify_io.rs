//! The one door from the music panel to the outside: the media session, Spotify, the volume, lyrics, pictures and the
//! browser. With MIMI_MUSIC_FAKE=<scene> nothing leaves the app: actions go to the log and the answers are made up
//! (spotify_fake.rs). The owner's player, volume and account are never touched by a test.

use crate::events::{Ev, push};
use crate::log::note;
use mimi_core::events::Emit;
use mimi_core::host::{Open, Opener};
use mimi_core::{async_runtime, audio, lyrics, media, sleep, spotify};
use serde_json::Value;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};

/// What a request to the Web API was for; the answer comes back with it.
#[derive(Clone, Debug, PartialEq)]
pub enum Tag {
    /// The player page: what plays now.
    Now(u32),
    /// Like, shuffle, repeat: the track and the two switches.
    Extras(u32),
    Liked(u32, Value),
    Tab(u32),
    /// A like, shuffle or repeat click: its number.
    Set(u32),
    /// A row of the list: a playlist (or a device) and its name, to say when it worked.
    Pick(bool, String),
    /// A player key or a seek: only a failure matters.
    Control,
}

pub enum Reply {
    Api(Tag, Result<Value, String>),
    /// The cover of picture number n, ready to show: RGBA, SIDE x SIDE.
    Art(u32, Option<Vec<u8>>),
    Thumb(String, Option<Vec<u8>>),
    Lyrics(String, Option<String>),
    Position(String, f64),
    Volume(f32),
    Login(Result<(), String>),
    /// The browser was asked to open the web player, or the Spotify dashboard.
    Web(Result<(), String>),
    Dashboard(Result<(), String>),
}

/// Cover pixels (112 px at 200 %) and list pictures.
pub const SIDE: u32 = 224;
pub const RADIUS: u32 = 44;
pub const THUMB: u32 = 56;
pub const THUMB_RADIUS: u32 = 16;

static MAIL: Mutex<Vec<Reply>> = Mutex::new(Vec::new());
static MEDIA: OnceLock<Sender<String>> = OnceLock::new();

/// The scene of a test run, None in real use.
pub fn fake() -> Option<&'static str> {
    static SCENE: OnceLock<Option<String>> = OnceLock::new();
    SCENE.get_or_init(|| std::env::var("MIMI_MUSIC_FAKE").ok().filter(|s| !s.is_empty())).as_deref()
}

/// The media session thread and the sleep timer that pauses it; both only read until the owner clicks.
pub fn start_media(emit: &Emit) {
    let (tx, rx) = std::sync::mpsc::channel();
    media::spawn(emit.clone(), rx);
    sleep::spawn(emit.clone(), tx.clone());
    let _ = MEDIA.set(tx);
}

fn post(reply: Reply) {
    MAIL.lock().unwrap_or_else(|e| e.into_inner()).push(reply);
    // Fails only when the loop has ended.
    let _ = slint::invoke_from_event_loop(|| push(Ev::Core("music".into(), Value::Null)));
}

/// A made-up answer: on the UI thread already, so no loop call from another thread is needed.
fn answer(reply: Reply) {
    MAIL.lock().unwrap_or_else(|e| e.into_inner()).push(reply);
    push(Ev::Core("music".into(), Value::Null));
}

pub fn take() -> Vec<Reply> {
    std::mem::take(&mut *MAIL.lock().unwrap_or_else(|e| e.into_inner()))
}

/// "toggle", "next", "prev" or "seek:<seconds>".
pub fn media_key(action: String) {
    if fake().is_some() {
        return note!("music fake media {action}");
    }
    if MEDIA.get().is_none_or(|tx| tx.send(action).is_err()) {
        note!("music: no media thread");
    }
}

pub fn api(tag: Tag, method: &'static str, path: String, body: Option<Value>) {
    if let Some(scene) = fake() {
        note!("music fake api {method} {path}");
        return answer(Reply::Api(tag, super::fake::api(scene, method, &path)));
    }
    async_runtime::spawn(async move {
        let result = spotify::spotify_api(method.to_owned(), path, body).await;
        post(Reply::Api(tag, result));
    });
}

/// The picture of the media session (a data: address), decoded off the UI thread.
pub fn art(number: u32, data_url: String) {
    async_runtime::spawn_blocking(move || {
        let pixels = media::cover::data_url_bytes(&data_url).and_then(|b| media::cover::square(&b, SIDE, RADIUS));
        post(Reply::Art(number, pixels));
    });
}

pub fn remote_art(number: u32, url: String) {
    if fake().is_some() {
        return answer(Reply::Art(number, Some(super::fake::picture(SIDE, RADIUS))));
    }
    async_runtime::spawn(async move {
        let bytes = media::cover::fetch(&url).await;
        post(Reply::Art(number, bytes.and_then(|b| media::cover::square(&b, SIDE, RADIUS))));
    });
}

pub fn thumb(url: String) {
    if fake().is_some() {
        return answer(Reply::Thumb(url, Some(super::fake::picture(THUMB, THUMB_RADIUS))));
    }
    async_runtime::spawn(async move {
        let bytes = media::cover::fetch(&url).await;
        let pixels = bytes.and_then(|b| media::cover::square(&b, THUMB, THUMB_RADIUS));
        post(Reply::Thumb(url, pixels));
    });
}

/// Time-synced lyrics (LRCLIB). The core asks only for things that look like songs.
pub fn lyrics(key: String, artist: String, title: String, duration: f64) {
    if let Some(scene) = fake() {
        return answer(Reply::Lyrics(key, super::fake::lyrics(scene)));
    }
    async_runtime::spawn(async move {
        let found = lyrics::lyrics(artist, title, duration).await.ok().flatten();
        post(Reply::Lyrics(key, found));
    });
}

/// The real position of the song: the stored one can be old.
pub fn position(key: String) {
    if fake().is_some() {
        return;
    }
    async_runtime::spawn(async move {
        if let Some(secs) = media::media_position().await {
            post(Reply::Position(key, secs));
        }
    });
}

/// Reads the Windows volume, or moves it by a step first.
pub fn volume(step: Option<f32>) {
    if fake().is_some() {
        if let Some(step) = step {
            note!("music fake volume step {step}");
        }
        return answer(Reply::Volume((0.42 + step.unwrap_or(0.0)).clamp(0.0, 1.0)));
    }
    async_runtime::spawn(async move {
        let level = match step {
            Some(delta) => audio::volume_step(delta).await,
            None => audio::volume_get().await,
        };
        post(Reply::Volume(level.unwrap_or(-1.0)));
    });
}

/// The end time of the sleep timer (ms), 0 = off. The core sends it as "sleep-timer" too.
pub fn sleep_set(emit: &Emit, minutes: u32) -> Option<i64> {
    if fake().is_some() {
        note!("music fake sleep {minutes}");
        return Some(if minutes == 0 { 0 } else { chrono::Utc::now().timestamp_millis() + i64::from(minutes) * 60_000 });
    }
    sleep::sleep_timer_set(emit, minutes).ok()
}

/// Opens a web address in the default browser. The core passes only its own fixed or checked addresses.
fn opener() -> Opener {
    Arc::new(|what| {
        let Open::Url(url) = what else { return Err("not a web address".into()) };
        if !url.starts_with("https://") {
            return Err("not a web address".into());
        }
        if fake().is_some() {
            // Never the address itself: a login address carries a one-time state.
            note!("music fake open browser");
            return Ok(());
        }
        // The shell's opener brings COM with it: this may run on a thread of our own.
        mimi_shell::opener::opener()(Open::Url(url)).map_err(|_| "Could not open the browser.".to_string())
    })
}

pub fn web_open() {
    browse(spotify::spotify_web_open, Reply::Web);
}

pub fn dashboard() {
    browse(spotify::spotify_dashboard, Reply::Dashboard);
}

/// From a thread of its own: the shell can take seconds, and the UI thread must not wait for it.
fn browse(run: fn(&Opener) -> Result<(), String>, reply: fn(Result<(), String>) -> Reply) {
    if fake().is_some() {
        return answer(reply(run(&opener())));
    }
    std::thread::spawn(move || post(reply(run(&opener()))));
}

/// Saves the Client ID (when typed) and runs the login in the browser.
pub fn connect(client_id: String) {
    if fake().is_some() {
        note!("music fake connect");
        return;
    }
    async_runtime::spawn(async move {
        let saved = if client_id.is_empty() { Ok(()) } else { spotify::spotify_set_client(client_id) };
        let result = match saved {
            Ok(()) => spotify::spotify_login(&opener()).await,
            Err(e) => Err(e),
        };
        post(Reply::Login(result));
    });
}
