//! Guided "Connect calendar": the clipboard watcher, the pending link and the commands the dialog uses.
//! Security: the raw address stays in this file's PENDING slot (memory only). The page gets the provider and a masked
//! preview. A manual paste crosses to Rust once and is checked here. Nothing here logs an address.

use super::link::{self, Link, Provider};
use super::{clipread, feed, store};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tauri_plugin_opener::OpenerExt;

/// Each start or stop of the watcher bumps this; an old watcher thread sees the change and ends.
static GEN: AtomicU64 = AtomicU64::new(0);
static PENDING: Mutex<Option<Link>> = Mutex::new(None);
/// One connect at a time (two at once could clear each other's saved link).
static CONNECT: Mutex<()> = Mutex::new(());
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
const POLL: Duration = Duration::from_millis(700);
const LIMIT: Duration = Duration::from_secs(180);

#[derive(Serialize, Clone)]
pub struct Found {
    provider: &'static str,
    masked: String,
}

#[derive(Serialize)]
pub struct Linked {
    name: String,
    provider: &'static str,
    count: usize,
    next_title: Option<String>,
    next_at: Option<i64>,
    /// The link was still on the clipboard and was cleared.
    cleared: bool,
}

fn found(l: &Link) -> Found {
    Found { provider: l.provider.key(), masked: link::mask(&l.url) }
}

fn pending(l: Option<Link>) {
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = l;
}

/// Starts watching the clipboard for a link of the chosen provider (about every 700 ms, at most 3 minutes).
/// "Other" is never taken from the clipboard: any address would match.
#[tauri::command]
pub fn calink_start(app: AppHandle, provider: String) -> Result<(), String> {
    let _ = APP.set(app.clone());
    let want = Provider::from_key(&provider).ok_or("Unknown calendar service.")?;
    let epoch = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    pending(None);
    if want == Provider::Other {
        return Ok(());
    }
    std::thread::spawn(move || {
        let (end, mut last) = (Instant::now() + LIMIT, 0);
        while GEN.load(Ordering::SeqCst) == epoch && Instant::now() < end {
            let now = clipread::seq();
            if now != last {
                match clipread::text() {
                    None if clipread::available() => {} // busy: look again next time
                    text => {
                        last = now;
                        if let Some(l) = text.and_then(|t| link::parse(&t).ok()).filter(|l| l.provider == want) {
                            let f = found(&l);
                            let mut slot = PENDING.lock().unwrap_or_else(|e| e.into_inner());
                            if GEN.load(Ordering::SeqCst) == epoch {
                                *slot = Some(l);
                                let _ = app.emit("calink-found", f); // under the lock: a later stop cannot slip in between
                            }
                        }
                    }
                }
            }
            std::thread::sleep(POLL);
        }
    });
    Ok(())
}

/// The dialog closed: stop watching and forget the link.
#[tauri::command]
pub fn calink_stop() {
    GEN.fetch_add(1, Ordering::SeqCst);
    pending(None);
}

/// The window went out of sight (full screen): stop watching and tell the dialog, which offers "look again".
pub fn pause() {
    GEN.fetch_add(1, Ordering::SeqCst);
    pending(None);
    if let Some(app) = APP.get() {
        let _ = app.emit("calink-paused", ());
    }
}

/// "Not this": forget the found link (the same clipboard text is not offered again until the clipboard changes).
#[tauri::command]
pub fn calink_reject() {
    pending(None);
}

/// A link typed or pasted into the dialog's own field.
#[tauri::command]
pub fn calink_paste(text: String) -> Result<Found, String> {
    let l = link::parse(&text).map_err(|e| e.message().to_string())?;
    let f = found(&l);
    GEN.fetch_add(1, Ordering::SeqCst); // a running watcher must not replace the pasted link
    pending(Some(l));
    Ok(f)
}

/// Opens the chosen provider's settings page in the browser. The page sends a key, never an address.
#[tauri::command]
pub fn calink_open(app: AppHandle, provider: String) -> Result<(), String> {
    let url = Provider::settings_url(&provider).ok_or("Unknown calendar service.")?;
    app.opener().open_url(url, None::<&str>).map_err(|_| "Could not open the browser.".to_string())
}

/// Runs blocking work (reqwest::blocking builds and drops its own runtime, which panics inside an async task) on the
/// blocking pool. A panic or a lost task becomes an error: the page never waits for an answer that cannot come.
pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    const FAIL: &str = "Could not check the calendar.";
    match tauri::async_runtime::spawn_blocking(move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))).await {
        Ok(Ok(r)) => r,
        _ => Err(FAIL.into()),
    }
}

/// Fetches the pending link once. Only a calendar that loads is saved.
#[tauri::command]
pub async fn calink_connect() -> Result<Linked, String> {
    blocking(connect_work).await
}

fn connect_work() -> Result<Linked, String> {
    let _one = CONNECT.lock().unwrap_or_else(|e| e.into_inner());
    let l = PENDING.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| Link { provider: l.provider, url: l.url.clone() }).ok_or("Nothing to connect. Copy the link first.")?;
    let id = store::id_for(&l.url);
    let cfg = store::load_checked()?; // a damaged list fails here, before any credential is written
    if cfg.calendars.iter().any(|e| e.id == id) {
        return Err("This calendar is already connected.".into());
    }
    if cfg.calendars.len() >= store::MAX_CALENDARS {
        return Err("Too many calendars. Remove one first.".into());
    }
    let text = feed::fetch(&feed::client(15), &l.url)?;
    let events = super::ical::upcoming(&text);
    let next = events.iter().filter(|e| e.at >= crate::alarms::now_ms()).min_by_key(|e| e.at);
    let out = (next.map(|e| e.title.chars().take(60).collect::<String>()), next.map(|e| e.at));
    store::save_url(&id, &l.url)?;
    let name = store::update(|c| {
        if c.calendars.iter().any(|e| e.id == id) {
            return Err("This calendar is already connected.".into());
        }
        let name = store::unique_name(&c.calendars, &feed::feed_name(&text).unwrap_or_else(|| l.provider.label().to_string()));
        c.calendars.push(store::Entry { id: id.clone(), name: name.clone(), provider: l.provider.key().into() });
        Ok(name)
    })
    .inspect_err(|_| {
        let _ = store::clear_url(&id); // no entry, no orphan credential
    })?;
    pending(None); // the watcher goes on until the dialog closes (calink_stop)
    super::refresh();
    let cleared = clipread::clear_if_holds(&l.url);
    Ok(Linked { name, provider: l.provider.key(), count: events.len(), next_title: out.0, next_at: out.1, cleared })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same way the command runs it: from a task on the async runtime's worker threads, building and dropping
    /// a blocking client (this panicked and hung Connect before).
    #[test]
    fn blocking_client_work_returns_from_an_async_task() {
        let out = tauri::async_runtime::block_on(async {
            tauri::async_runtime::spawn(async {
                blocking(|| {
                    let http = feed::client(2);
                    feed::fetch(&http, "https://127.0.0.1/a.ics").map(|_| ()) // refused before any request, but the client is built and dropped
                })
                .await
            })
            .await
            .unwrap()
        });
        assert_eq!(out.unwrap_err(), "The address points to a private or unknown host.");
    }

    #[test]
    fn a_panic_in_the_work_is_an_error_not_a_hang() {
        let out: Result<(), String> = tauri::async_runtime::block_on(blocking(|| panic!("boom")));
        assert_eq!(out.unwrap_err(), "Could not check the calendar.");
    }
}

/// Removes a calendar and its saved address. A failure to delete the credential keeps the entry.
#[tauri::command]
pub fn calink_remove(id: String) -> Result<(), String> {
    if id == "legacy" {
        store::clear_legacy()?; // an old address that could not be moved
        super::refresh();
        return Ok(());
    }
    if !store::id_ok(&id) {
        return Err("Unknown calendar.".into());
    }
    store::clear_url(&id)?;
    store::update(|c| {
        c.calendars.retain(|e| e.id != id);
        Ok(())
    })?;
    super::refresh();
    Ok(())
}
