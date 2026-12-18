//! The Tauri side of the phone transfer: commands for the page, and received files joining the shelf.
use super::{Cfg, Handle, Status, net, qr, start};
use crate::shelf::{self, Item};
use chrono::Local;
use serde::Serialize;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Emitter};

static SESSION: Mutex<Option<Handle>> = Mutex::new(None);

fn session() -> std::sync::MutexGuard<'static, Option<Handle>> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Serialize)]
pub struct Adapter {
    ip: String,
    name: String,
}

#[derive(Serialize)]
pub struct Info {
    url: String,
    /// data:image/svg+xml;base64,...
    qr: String,
    /// Seconds until the link closes by itself.
    secs: u64,
    /// The file name when sending, "" when receiving.
    name: String,
    status: Status,
}

fn info(h: &Handle, name: String) -> Info {
    let secs = if h.stopped() { 0 } else { h.ends.saturating_duration_since(Instant::now()).as_secs() };
    Info { url: h.url.clone(), qr: qr::data_url(&h.url).unwrap_or_default(), secs, name, status: h.status() }
}

#[cfg(windows)]
fn dropped(p: &str) -> bool {
    crate::drop::was_dropped(p)
}
#[cfg(not(windows))]
fn dropped(_: &str) -> bool {
    false
}

/// Wi-Fi and Ethernet addresses a phone can reach (the page shows chips when there are several).
#[tauri::command(async)]
pub fn beam_adapters() -> Vec<Adapter> {
    net::adapters().into_iter().map(|n| Adapter { ip: n.ip.to_string(), name: n.name }).collect()
}

/// Starts a session on one of those addresses. `id` (a shelf item) or `path` (a dropped file) means send; neither means receive.
#[tauri::command(async)]
pub fn beam_start(app: AppHandle, ip: String, id: Option<String>, path: Option<String>) -> Result<Info, String> {
    let ip: Ipv4Addr = ip.parse().map_err(|_| "no-wifi".to_string())?;
    if !net::adapters().iter().any(|n| n.ip == ip) {
        return Err("no-wifi".into()); // only an address Mimi itself listed
    }
    let dest = shelf::dir(&app)?;
    let from: Option<PathBuf> = match (id, path) {
        (Some(id), _) => {
            let it = shelf::find(&app, &id)?;
            if !shelf::safe_name(&it.file) {
                return Err("Nothing to send.".into());
            }
            Some(dest.join(&it.file))
        }
        (None, Some(p)) if dropped(&p) => Some(PathBuf::from(p)),
        (None, Some(_)) => return Err("Drop the file on Mimi first.".into()), // never a path the page made up
        _ => None,
    };
    let send = match from {
        Some(p) => {
            let p = std::fs::canonicalize(&p).map_err(|_| "That file is gone.".to_string())?; // fixed now; a later swap changes nothing
            let len = std::fs::metadata(&p).ok().filter(|m| m.is_file()).ok_or("That is not a file.")?.len();
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            Some((p, name, len))
        }
        None => None,
    };
    let name = send.as_ref().map(|s| s.1.clone()).unwrap_or_default();
    let mut slot = session(); // one guard from the take to the store: two starts cannot both win
    if let Some(old) = slot.take() {
        old.stop();
    }
    let (a1, a2) = (app.clone(), app.clone());
    let mut cfg = Cfg::new(ip, send, dest);
    if cfg.send.is_none() {
        cfg.desk = super::desk::desktop_dir(); // receive mode: the Desktop is always the second target
    }
    let h = start(cfg, move |s| { let _ = a1.emit("beam", s.clone()); }, move |p, n, b| add_received(&a2, p, n, b)).map_err(|e| e.to_string())?;
    let out = info(&h, name);
    *slot = Some(h);
    Ok(out)
}

#[tauri::command]
pub fn beam_stop() {
    if let Some(h) = session().take() {
        h.stop();
    }
}

/// Called when Mimi quits.
pub fn shutdown() {
    beam_stop();
}

/// A file from the phone becomes a pinned shelf item (pinned: trim() never expires it).
fn add_received(app: &AppHandle, path: &Path, name: &str, bytes: u64) {
    let Ok(d) = shelf::dir(app) else { return };
    let id = shelf::new_id();
    let ext = Path::new(name).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let (mut w, mut h) = (0, 0);
    if bytes <= 25 * 1024 * 1024 && ["png", "jpg", "jpeg", "gif", "webp", "bmp"].contains(&ext.as_str()) {
        // A broken picture from a phone must not close Mimi: decoder panics are caught.
        let made = std::panic::catch_unwind(|| image::open(path).ok().map(|img| (img.width(), img.height(), shelf::thumb_jpeg(&img))));
        if let Ok(Some((iw, ih, t))) = made {
            (w, h) = (iw, ih);
            if let Some(t) = t {
                let _ = std::fs::write(d.join(format!("{id}.t.jpg")), t);
            }
        }
    }
    let item = Item { id, kind: "file".into(), name: name.to_string(), file: name.to_string(), w, h, bytes, at: Local::now().timestamp_millis(), text: String::new(), pinned: true };
    let mut list = shelf::items(app);
    list.insert(0, item);
    shelf::commit(app, &mut list);
}
