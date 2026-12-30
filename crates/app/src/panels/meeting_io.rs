//! The one door of the calendar features. Every Google call, calendar request, browser open and clipboard write of
//! the panel goes through here, and each has a made-up twin. With MIMI_CALENDAR_FAKE=<scene>, and in every test run
//! (MIMI_MUSIC_FAKE, --log-input, --off-screen, cargo test), nothing leaves the app.
//! Scenes: off (the default of a test run), on, full, empty, offline, expired, error, held, found, wait, fail, soon.
//! Never log a secret, a token or a calendar link.

use super::fake;
use crate::backend::Backend;
use crate::events::{self, Ev};
use crate::log::note;
use crate::win;
use mimi_core::events::Emit;
use mimi_core::gcal::api::NewEvent;
use mimi_core::{async_runtime, calendar, gcal, meeting};
use serde_json::{Value, json};
use std::sync::OnceLock;
use std::sync::atomic::Ordering::Relaxed;

static EMIT: OnceLock<Emit> = OnceLock::new();

/// A test run: it must not reach the owner's accounts, browser or clipboard.
fn test_run() -> bool {
    cfg!(test) || std::env::var_os("MIMI_MUSIC_FAKE").is_some() || win::TEST_MESSAGES.load(Relaxed) || win::OFF_SCREEN.load(Relaxed)
}

/// The scene of a made-up service; None: the real one. Read with std::env, so that it also works in a release build.
pub fn scene() -> Option<&'static str> {
    static SCENE: OnceLock<Option<String>> = OnceLock::new();
    SCENE.get_or_init(|| std::env::var("MIMI_CALENDAR_FAKE").ok().filter(|s| !s.is_empty()).or_else(|| test_run().then(|| "off".to_owned()))).as_deref()
}

/// A made-up run (backend.rs: it gets credential names of its own).
pub fn is_fake() -> bool {
    scene().is_some()
}

/// Called before each real request: a unit test that gets here fails.
pub(super) fn real_only() {
    if cfg!(test) {
        panic!("a test would start a real calendar request");
    }
}

fn opener() -> mimi_core::host::Opener {
    mimi_shell::opener::opener()
}

/// An answer for the panel, from any thread. No secret goes into it.
pub(super) fn reply(op: &str, tag: u64, result: Result<Value, String>) {
    let value = match result {
        Ok(data) => json!({"op": op, "tag": tag, "data": data}),
        Err(err) => json!({"op": op, "tag": tag, "err": err}),
    };
    send("meeting-reply", value);
}

pub(super) fn send(name: &str, value: Value) {
    let name = name.to_owned();
    // Fails only when the loop has ended (and in tests, which have none).
    let _ = slint::invoke_from_event_loop(move || events::push(Ev::Core(name, value)));
}

/// Starts the calendar reader of the core. Its alarms need the alarm service: "alarm" is above "meeting" in panels.list.
pub fn start(backend: &Backend) {
    let _ = EMIT.set(backend.emit.clone());
    note!("calendar service: {}", scene().map_or("real".to_owned(), |s| format!("fake, scene {s}")));
    // What a made-up run left behind (also one that was killed) must not ring later.
    fake::clear();
    match scene() {
        // Made-up meetings are written into alarms.json, so only in a test run.
        Some(scene) if test_run() => fake::start(scene),
        Some(scene) => note!("calendar fake {scene}: no meetings are made outside a test run"),
        None => {
            real_only();
            calendar::spawn(&backend.dir, &backend.emit);
        }
    }
}

/// Before the app ends: no clipboard watch stays. The reader saves its own cache at each round.
pub fn stop() {
    link_stop();
    // Only a made-up run made meetings; the real one must not wait for the alarm store here.
    if scene().is_some() {
        fake::clear();
    }
}

pub fn status() -> Value {
    match scene() {
        Some(_) => fake::status(),
        None => serde_json::to_value(calendar::calendar_status()).unwrap_or_default(),
    }
}

/// "off", "on" or "expired". The real one reads Credential Manager: the panel keeps what it got.
pub fn google_state() -> String {
    match scene() {
        Some(_) => fake::google_state(),
        None => {
            real_only();
            gcal::state().to_owned()
        }
    }
}

pub fn login(id: Option<String>, secret: Option<String>) {
    if scene().is_some() {
        note!("calendar fake login");
        return fake::login();
    }
    real_only();
    let Some(emit) = EMIT.get().cloned() else { return };
    async_runtime::spawn(async move {
        let result = gcal::gcal_login(&emit, &opener(), id, secret).await;
        reply("login", 0, result.map(|()| Value::Null));
    });
}

pub fn logout() {
    if scene().is_some() {
        note!("calendar fake logout");
        return fake::logout();
    }
    real_only();
    let Some(emit) = EMIT.get().cloned() else { return };
    async_runtime::spawn_blocking(move || reply("logout", 0, gcal::gcal_logout(&emit).map(|()| Value::Null)));
}

pub fn create(tag: u64, event: NewEvent) {
    if scene().is_some() {
        note!("calendar fake create minutes={} meet={}", event.minutes, event.meet);
        return fake::create(tag, event.meet);
    }
    real_only();
    let Some(emit) = EMIT.get().cloned() else { return };
    async_runtime::spawn(async move {
        let result = gcal::gcal_create(&emit, event).await;
        reply("create", tag, result.map(|c| serde_json::to_value(c).unwrap_or_default()));
    });
}

/// Puts an alarm into Google Calendar, updates it, or takes it out. The made-up one stores no event id: the core
/// would later call Google for it.
pub fn gsync(alarm: String, on: bool, tz: Option<String>) {
    if scene().is_some() {
        note!("calendar fake gsync on={on}");
        return fake::gsync();
    }
    real_only();
    let Some(emit) = EMIT.get().cloned() else { return };
    async_runtime::spawn(async move {
        let result = mimi_core::alarms::gsync::alarm_gsync(emit, alarm, on, tz).await;
        reply("gsync", 0, result.map(|()| Value::Null));
    });
}

/// Watches the clipboard for a link of this service (the made-up one does not look at the clipboard).
pub fn link_start(provider: &str) -> Result<(), String> {
    if scene().is_some() {
        note!("calendar fake watch {provider}");
        fake::watch(provider);
        return Ok(());
    }
    real_only();
    let Some(emit) = EMIT.get() else { return Err("Could not check the calendar.".into()) };
    calendar::watch::calink_start(emit, provider.to_owned())
}

pub fn link_stop() {
    if scene().is_none() {
        real_only();
        calendar::watch::calink_stop();
    }
}

pub fn link_reject() {
    if scene().is_none() {
        real_only();
        calendar::watch::calink_reject();
    }
}

/// A typed or pasted link: the masked preview. The address itself stays in the core.
pub fn link_paste(text: String) -> Result<String, String> {
    if scene().is_some() {
        return calendar::link::parse(&text).map(|l| calendar::link::mask(&l.url)).map_err(|e| e.message().to_owned());
    }
    real_only();
    let found = calendar::watch::calink_paste(text)?;
    Ok(serde_json::to_value(found).ok().and_then(|v| v["masked"].as_str().map(str::to_owned)).unwrap_or_default())
}

pub fn link_connect(tag: u64) {
    if scene().is_some() {
        note!("calendar fake connect");
        return fake::connect(tag);
    }
    real_only();
    async_runtime::spawn(async move {
        let result = calendar::watch::calink_connect().await;
        reply("connect", tag, result.map(|l| serde_json::to_value(l).unwrap_or_default()));
    });
}

pub fn remove(id: String) {
    if scene().is_some() {
        note!("calendar fake remove");
        return fake::remove(&id);
    }
    real_only();
    async_runtime::spawn_blocking(move || {
        let result = calendar::watch::calink_remove(id);
        reply("remove", 0, result.map(|()| Value::Null));
    });
}

/// Which key asked to open something or to join: it gets the answer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum From {
    Event,
    Setup,
    Provider,
    List,
    Card,
    Ring,
}

impl From {
    pub const ALL: [From; 6] = [From::Event, From::Setup, From::Provider, From::List, From::Card, From::Ring];
}

/// The browser is asked from a worker thread: a slow Windows shell must not freeze the panel.
fn away(from: From, id: String, work: impl FnOnce() -> Result<(), String> + Send + 'static) {
    async_runtime::spawn_blocking(move || opened(from, &id, work()));
}

fn opened(from: From, id: &str, result: Result<(), String>) {
    send("meeting-reply", json!({"op": "open", "tag": from as u64, "id": id, "err": result.err()}));
}

/// The settings page of a service (the core has the fixed addresses).
pub fn open_provider(provider: &str) {
    if scene().is_some() {
        return note!("calendar fake open settings of {provider}");
    }
    real_only();
    let provider = provider.to_owned();
    away(From::Provider, String::new(), move || calendar::watch::calink_open(&opener(), provider));
}

/// One of the three Google Cloud pages.
pub fn open_setup_page(step: u8) {
    if scene().is_some() {
        return note!("calendar fake open setup page {step}");
    }
    real_only();
    away(From::Setup, String::new(), move || gcal::gcal_open_page(&opener(), step));
}

/// The saved event. The core opens Google Calendar pages only.
pub fn open_event(url: String) {
    if scene().is_some() {
        return note!("calendar fake open event");
    }
    real_only();
    away(From::Event, String::new(), move || gcal::gcal_open_link(&opener(), url));
}

pub fn copy(text: String) -> Result<(), String> {
    if scene().is_some() {
        note!("calendar fake copy");
        return Ok(());
    }
    real_only();
    mimi_core::shelf::clip::clipboard_write(text)
}

/// Joins a meeting by its id. The core finds the link and checks it with meeting::allowed before it opens.
/// Err: there is no link. Ok: the browser is being asked, and the answer comes to `from`.
pub fn join(from: From, id: String) -> Result<(), String> {
    let link = meeting::link_for(&id).filter(|l| meeting::allowed(l)).ok_or("This meeting has no link.")?;
    if scene().is_some() {
        note!("calendar fake join host={}", link.split('/').nth(2).unwrap_or_default());
        opened(from, &id, Ok(()));
        return Ok(());
    }
    real_only();
    away(from, id.clone(), move || meeting::meeting_join(&opener(), id));
    Ok(())
}
