//! In-app updates from GitHub Releases (tauri-plugin-updater). Every update is signed: Mimi holds
//! the public key (tauri.conf.json, plugins.updater.pubkey) and refuses a file it did not sign.

use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

static PENDING: Mutex<Option<Update>> = Mutex::new(None);
/// One install at a time (the main-menu chip and the Settings button can both start one).
static INSTALLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Checks now. Returns the new version, or None when Mimi is up to date.
/// A found update is announced to the page ("update-ready") and kept for update_install.
pub async fn check(app: &AppHandle) -> Result<Option<String>, String> {
    let found = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    let version = found.as_ref().map(|u| u.version.clone());
    *PENDING.lock().unwrap() = found;
    if let Some(v) = &version {
        let _ = app.emit("update-ready", v);
    }
    Ok(version)
}

/// Checks a minute after start, then every 6 hours. Release builds only: a dev build has no
/// installer to replace.
pub fn spawn(app: &AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        loop {
            // Offline or GitHub down: try again next round, quietly.
            let _ = tauri::async_runtime::block_on(check(&app));
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}

/// "Check for updates" in the Settings panel: the new version, or None when up to date.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<String>, String> {
    check(&app).await
}

/// The waiting update's version, for a page that loaded after the check.
#[tauri::command]
pub fn update_pending() -> Option<String> {
    PENDING.lock().unwrap().as_ref().map(|u| u.version.clone())
}

/// Downloads the update, checks its signature, runs the installer and restarts Mimi.
/// Emits "update-progress" (0..100) while it downloads.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    let up = PENDING.lock().unwrap().clone().ok_or("No update is waiting.")?;
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Err("The update is already installing.".into());
    }
    let (mut got, mut last) = (0u64, 0u64);
    let progress = |n: usize, total: Option<u64>| {
        got += n as u64;
        let pct = total.filter(|t| *t > 0).map(|t| got * 100 / t).unwrap_or(0);
        if pct != last {
            last = pct;
            let _ = app.emit("update-progress", pct);
        }
    };
    if let Err(e) = up.download_and_install(progress, || {}).await {
        INSTALLING.store(false, Ordering::SeqCst);
        return Err(e.to_string());
    }
    // Windows: download_and_install runs the installer (/P /UPDATE /R) and calls process::exit(0) itself
    // (tauri-plugin-updater updater.rs install_inner), so the NSIS installer starts the new Mimi (.onInstSuccess,
    // /R). This restart only runs on other platforms.
    app.restart();
}
