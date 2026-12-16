mod alarms;
mod audio;
mod calendar;
mod lyrics;
mod media;
mod convert;
mod greeting;
mod settings;
mod updater;
#[cfg(windows)]
mod convert_setup;
#[cfg(windows)]
mod drop;
mod sleep;
mod spotify;
mod status;
mod system;

use serde::Serialize;
use std::{sync::mpsc, thread, time::Duration};
use tauri::{
    AppHandle, Emitter, Listener, Manager, PhysicalPosition, State, WebviewWindow,
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::TrayIconBuilder,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Ctrl+Alt+M tucks Mimi away or brings it back (the page owns the tuck state).
/// If another program already owns the keys, Mimi runs without the hotkey.
fn register_hotkey(app: &AppHandle) {
    let keys = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyM);
    let plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_handler(move |app, sc, ev| {
            if *sc == keys && ev.state() == ShortcutState::Pressed {
                let _ = app.emit("hotkey-tuck", ());
            }
        })
        .build();
    // ponytail: the error only goes to stderr, which a release build does not show.
    // Upgrade: show it in the future Settings panel.
    let res = app
        .plugin(plugin)
        .map_err(|e| e.to_string())
        .and_then(|_| app.global_shortcut().register(keys).map_err(|e| e.to_string()));
    if let Err(e) = res {
        eprintln!("mimi: Ctrl+Alt+M hotkey not available: {e}");
    }
}

/// Sends play/pause/skip/seek actions to the media thread.
struct MediaTx(mpsc::Sender<String>);

#[tauri::command]
fn media_control(action: String, tx: State<MediaTx>) {
    let _ = tx.0.send(action);
}

#[derive(Clone, Serialize, PartialEq)]
struct Cursor {
    x: f64,
    y: f64,
}

/// Puts the window at the top center of the primary monitor.
fn place_window(win: &WebviewWindow) -> tauri::Result<()> {
    if let Some(m) = win.primary_monitor()? {
        let size = win.outer_size()?;
        let x = m.position().x + (m.size().width as i32 - size.width as i32) / 2;
        win.set_position(PhysicalPosition::new(x, m.position().y))?;
    }
    Ok(())
}

/// The window ignores the mouse most of the time (clicks pass through to the desktop),
/// so the webview cannot see the cursor. Rust reads the global cursor and sends it,
/// in CSS pixels relative to the window, about 60 times a second when it moves.
fn spawn_cursor_loop(app: AppHandle, win: WebviewWindow) {
    thread::spawn(move || {
        let mut last = Cursor { x: f64::NAN, y: f64::NAN };
        loop {
            thread::sleep(Duration::from_millis(16));
            let (Ok(c), Ok(p), Ok(s)) = (app.cursor_position(), win.outer_position(), win.scale_factor()) else {
                continue;
            };
            let cur = Cursor { x: ((c.x - p.x as f64) / s).round(), y: ((c.y - p.y as f64) / s).round() };
            if cur != last {
                let _ = win.emit("cursor", &cur);
                last = cur;
            }
        }
    });
}

/// "Start with Windows" is on by default (owner request 2026-12-16): turned on once, at the first
/// start of an installed Mimi. A later "off" in the tray stays off (the marker file remembers).
/// Each start refreshes the entry, so it points at this Mimi.exe after an update or a move.
/// Dev builds never register themselves: Windows must not start target\debug\mimi.exe.
fn autostart_default(app: &AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    let al = app.autolaunch();
    let Ok(dir) = app.path().app_config_dir() else { return };
    let mark = dir.join("autostart-default-done");
    if !mark.exists() {
        if al.enable().is_ok() {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(&mark, "");
        }
    } else if al.is_enabled().unwrap_or(false) {
        let _ = al.enable();
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let auto = CheckMenuItem::with_id(app, "autostart", "Start with Windows", true, enabled, None::<&str>)?;
    let sp_label = |on: bool| if on { "Disconnect Spotify" } else { "Connect Spotify" };
    let sp_item = MenuItem::with_id(app, "spotify", sp_label(spotify::is_connected(app)), true, None::<&str>)?;
    let voice = CheckMenuItem::with_id(app, "voice", "Greeting voice", true, greeting::enabled(app), None::<&str>)?;
    let upd = MenuItem::with_id(app, "update", "Check for updates", true, None::<&str>)?;
    let set = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Mimi", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&set, &auto, &voice, &sp_item, &upd, &quit])?;
    // A change in the Settings panel ticks the tray items too.
    let (v2, a2) = (voice.clone(), auto.clone());
    app.listen("settings", move |ev| {
        let p = ev.payload();
        let _ = v2.set_checked(p.contains("\"voice\":true"));
        let _ = a2.set_checked(p.contains("\"autostart\":true"));
    });
    let item = sp_item.clone();
    app.listen("spotify-status", move |ev| {
        let on = ev.payload().contains("\"connected\":true");
        let _ = item.set_text(sp_label(on));
    });
    let mut tray = TrayIconBuilder::with_id("mimi").tooltip("Mimi").menu(&menu);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(move |app, ev| match ev.id().as_ref() {
        "quit" => app.exit(0),
        "settings" => {
            let _ = app.emit("open-settings", ());
        }
        "voice" => {
            let _ = voice.set_checked(greeting::toggle(app));
            settings::changed(app);
        }
        "update" => {
            let (app, upd) = (app.clone(), upd.clone());
            let _ = upd.set_text("Checking…");
            tauri::async_runtime::spawn(async move {
                let text = match updater::check(&app).await {
                    Ok(Some(v)) => format!("Update {v} ready: open Mimi"),
                    Ok(None) => format!("Mimi {} is up to date", app.package_info().version),
                    Err(_) => "Update check failed: try later".into(),
                };
                let _ = upd.set_text(text);
            });
        }
        "spotify" => {
            if spotify::is_connected(app) {
                let _ = spotify::logout(app, &app.state::<spotify::Spotify>());
            } else {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = spotify::connect(app.clone()).await {
                        let _ = app.emit("spotify-error", e);
                    }
                });
            }
        }
        "autostart" => {
            let al = app.autolaunch();
            let on = al.is_enabled().unwrap_or(false);
            // A dev build must never put target\debug\mimi.exe into Windows startup.
            let res = if on { al.disable() } else if cfg!(debug_assertions) { Ok(()) } else { al.enable() };
            if let Err(e) = res {
                eprintln!("mimi: autostart change failed: {e}");
            }
            let _ = auto.set_checked(al.is_enabled().unwrap_or(on));
            settings::changed(app);
        }
        _ => {}
    })
    .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let (tx, rx) = mpsc::channel::<String>();
    let sleep_tx = tx.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(convert::Converted::default())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![greeting::AUTOSTART_ARG])))
        .manage(MediaTx(tx))
        .manage(spotify::Spotify::default())
        .invoke_handler(tauri::generate_handler![
            media_control,
            audio::volume_step,
            lyrics::lyrics,
            alarms::alarms_list,
            alarms::alarm_add,
            alarms::alarm_done,
            alarms::alarm_delete,
            alarms::alarm_snooze,
            calendar::calendar_set,
            calendar::calendar_status,
            spotify::spotify_status,
            status::status_now,
            sleep::sleep_timer_set,
            sleep::sleep_timer_now,
            spotify::spotify_login,
            spotify::spotify_logout,
            spotify::spotify_set_client,
            spotify::spotify_dashboard,
            updater::update_pending,
            updater::update_install,
            greeting::greeting,
            settings::settings_get,
            settings::settings_set,
            updater::update_check,
            spotify::spotify_api,
            convert::convert_file,
            convert::convert_browse,
            convert::convert_open,
            #[cfg(windows)]
            convert_setup::convert_tools,
            #[cfg(windows)]
            convert_setup::convert_install,
            #[cfg(windows)]
            drop::drop_attach
        ])
        .setup(move |app| {
            let win = app.get_webview_window("main").expect("main window is in tauri.conf.json");
            place_window(&win)?;
            win.set_ignore_cursor_events(true)?;
            win.show()?;
            spawn_cursor_loop(app.handle().clone(), win.clone());
            system::spawn_fullscreen_watch(win);
            audio::spawn(app.handle().clone());
            alarms::spawn(app.handle());
            calendar::spawn(app.handle());
            status::spawn(app.handle().clone());
            media::spawn(app.handle().clone(), rx);
            sleep::spawn(app.handle().clone(), sleep_tx);
            autostart_default(app.handle());
            build_tray(app.handle())?;
            updater::spawn(app.handle()); // after autostart_default: the tick shows the real state
            register_hotkey(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Mimi");
}
