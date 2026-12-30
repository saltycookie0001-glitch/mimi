//! Settings panel (src/settings.ts): the same switches as the tray menu, in one place.
//! Every change, from the panel or the tray, is sent as a "settings" event so both stay in step.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

#[derive(Serialize, Clone)]
pub struct Settings {
    voice: bool,
    autostart: bool,
    version: String,
}

fn current(app: &AppHandle) -> Settings {
    Settings {
        voice: crate::greeting::enabled(app),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
        version: app.package_info().version.to_string(),
    }
}

/// Tells the panel and the tray that a setting changed.
pub fn changed(app: &AppHandle) {
    let _ = app.emit("settings", current(app));
}

#[tauri::command]
pub fn settings_get(app: AppHandle) -> Settings {
    current(&app)
}

/// Turns one switch on or off. Only the names below exist.
#[tauri::command]
pub fn settings_set(app: AppHandle, key: String, on: bool) -> Result<Settings, String> {
    match key.as_str() {
        "voice" => {
            if crate::greeting::enabled(&app) != on {
                crate::greeting::toggle(&app);
            }
        }
        "autostart" => {
            if crate::trial::ON {
                return Err("Dev builds do not change Start with Windows.".into()); // the trial is not for Windows startup
            }
            // A dev build must never put target\debug\mimi.exe into Windows startup.
            if cfg!(debug_assertions) && on {
                return Err("Dev builds do not change Start with Windows.".into());
            }
            let al = app.autolaunch();
            if on { al.enable() } else { al.disable() }.map_err(|e| e.to_string())?;
            if let Ok(dir) = app.path().app_config_dir() {
                crate::installdir::intent_set(&dir, on);
            }
        }
        _ => return Err("Unknown setting.".into()),
    }
    changed(&app);
    Ok(current(&app))
}
