// Dev-only test hooks read an environment variable. Release builds drop the call and its name
// (cargo build --features testhooks keeps them for CDP checks).
#[cfg(any(debug_assertions, feature = "testhooks"))]
macro_rules! hook { ($n:literal) => { std::env::var($n).ok() }; }
#[cfg(not(any(debug_assertions, feature = "testhooks")))]
macro_rules! hook { ($n:literal) => { None::<String> }; }

mod activity;
mod alarms;
mod ask;
mod audio;
mod boost;
mod breaks;
mod calendar;
mod datafile;
mod focus;
mod gcal;
mod grow;
mod lang;
mod lyrics;
mod media;
mod meeting;
mod pageprefs;
mod pcstate;
mod sysmon;
mod pick;
mod quicknote;
mod convert;
mod cursor;
mod greeting;
mod installdir;
mod settings;
mod shelf;
mod updater;
mod weather;
#[cfg(windows)]
mod convert_setup;
#[cfg(windows)]
mod drop;
mod sleep;
mod spotify;
mod stats;
mod status;
mod system;
mod todo;
#[cfg(any(debug_assertions, feature = "testhooks"))]
mod testemits;
mod tour;
mod trial;
mod whatsnew;
mod winwatch;

use std::sync::mpsc;
use tauri::{
    AppHandle, Emitter, Listener, Manager, PhysicalPosition, State, WebviewWindow,
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::TrayIconBuilder,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Ctrl+Alt+M tucks Mimi away or brings it back (the page owns the tuck state).
/// Ctrl+Alt+N opens the quick note field (quicknote.rs).
/// Ctrl+Alt+T opens Today (the to-do list).
/// Ctrl+Alt+C starts the colour picker (pick.rs; Enter and Esc are taken only while it runs).
/// If another program already owns the keys, Mimi runs without that hotkey.
fn register_hotkey(app: &AppHandle) {
    let ctrl_alt = Some(Modifiers::CONTROL | Modifiers::ALT);
    let (tuck, note, color, today) = (Shortcut::new(ctrl_alt, Code::KeyM), Shortcut::new(ctrl_alt, Code::KeyN), Shortcut::new(ctrl_alt, Code::KeyC), Shortcut::new(ctrl_alt, Code::KeyT));
    let (enter, esc) = pick::keys();
    let plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_handler(move |app, sc, ev| {
            if ev.state() != ShortcutState::Pressed {
                return;
            }
            if *sc == tuck {
                let _ = app.emit("hotkey-tuck", ());
            } else if *sc == note {
                quicknote::hotkey(app);
            } else if *sc == today {
                quicknote::hotkey_for(app, "hotkey-today"); // Ctrl+Alt+T opens Today and focuses its input (today.ts); the keyboard is taken like for a note
            } else if *sc == color {
                pick::hotkey(app);
            } else if *sc == enter || *sc == esc {
                pick::pressed(*sc == enter);
            }
        })
        .build();
    // ponytail: the error only goes to stderr, which a release build does not show.
    // Upgrade: show it in the future Settings panel.
    if let Err(e) = app.plugin(plugin) {
        eprintln!("mimi: hotkeys not available: {e}");
        return;
    }
    for (keys, name) in [(tuck, "M"), (note, "N"), (color, "C"), (today, "T")] {
        if let Err(e) = app.global_shortcut().register(keys) {
            eprintln!("mimi: Ctrl+Alt+{name} hotkey not available: {e}");
        }
    }
}

/// Sends play/pause/skip/seek actions to the media thread.
struct MediaTx(mpsc::Sender<String>);

#[tauri::command]
fn media_control(action: String, tx: State<MediaTx>) {
    let _ = tx.0.send(action);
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

/// "Start with Windows" is on by default (owner request 2026-12-16): turned on once, at the first
/// start of an installed Mimi. A later "off" in the tray stays off (the marker file remembers).
/// Each start refreshes the entry, so it points at this Mimi.exe after an update or a move.
/// Dev builds and copies outside the install folders never register themselves: Windows must not start target\debug\mimi.exe or a test exe.
fn autostart_default(app: &AppHandle) {
    if trial::ON || cfg!(debug_assertions) || !installdir::running_installed() {
        return; // a test, trial or portable copy must not move the Run key (installdir.rs)
    }
    let al = app.autolaunch();
    let Ok(dir) = app.path().app_config_dir() else { return };
    let mark = dir.join("autostart-default-done");
    if !mark.exists() {
        if al.enable().is_ok() {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(&mark, "");
            installdir::intent_set(&dir, true);
        }
        return;
    }
    // First start after 0.3.2: the intent file is new, so take the state of this moment.
    // A held file: nothing is guessed, saved or repaired now; the next start tries again.
    let Some(wanted) = installdir::wanted_at_start(&dir, || al.is_enabled().unwrap_or(false), |on| installdir::intent_set(&dir, on)) else { return };
    // Run-key self-repair (installdir::run_key_action): the NSIS uninstaller of a /S update deletes the value.
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let current = convert_setup::run_value("Software\\Microsoft\\Windows\\CurrentVersion\\Run", "Mimi");
    if installdir::run_key_action(wanted, &current, &exe) == installdir::RunAction::Write {
        let _ = al.enable();
    }
}

/// Before the process ends (Quit, or the update installer): one more try for what a held file kept in memory.
/// Each store does nothing when it has nothing waiting. What is still held then is lost; the files stay as they are.
pub(crate) fn flush_waiting(app: &AppHandle) {
    alarms::flush();
    focus::flush();
    shelf::flush(app);
    spotify::flush(app);
    todo::flush();
    installdir::flush_choice();
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let enabled = app.autolaunch().is_enabled().unwrap_or(false);
    use lang::tr;
    let auto = CheckMenuItem::with_id(app, "autostart", tr("Start with Windows", "Запуск с Windows", "Windows ilə başlat"), true, enabled, None::<&str>)?;
    let sp_label = |on: bool| if on { tr("Disconnect Spotify", "Отключить Spotify", "Spotify: əlaqəni kəs") } else { tr("Connect Spotify", "Подключить Spotify", "Spotify: qoşul") };
    let sp_item = MenuItem::with_id(app, "spotify", sp_label(spotify::is_connected(app)), true, None::<&str>)?;
    let voice = CheckMenuItem::with_id(app, "voice", tr("Greeting voice", "Голосовое приветствие", "Səsli salamlama"), true, greeting::enabled(app), None::<&str>)?;
    let upd = MenuItem::with_id(app, "update", tr("Check for updates", "Проверить обновления", "Yeniləmələri yoxla"), true, None::<&str>)?;
    let set = MenuItem::with_id(app, "settings", tr("Settings…", "Настройки…", "Parametrlər…"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", tr("Quit Mimi", "Выйти из Mimi", "Mimidən çıx"), true, None::<&str>)?;
    // "Stop alarm": enabled only while an alarm rings (the page can be out of reach: hidden, covered); it stops every ringing alarm, like Stop.
    let stop_label = || tr("Stop alarm", "Остановить будильник", "Zəngli saatı dayandır");
    let stop = MenuItem::with_id(app, "stop_alarm", stop_label(), alarms::RINGING.load(std::sync::atomic::Ordering::SeqCst), None::<&str>)?;
    let menu = Menu::with_items(app, &[&stop, &set, &auto, &voice, &sp_item, &upd, &quit])?;
    let stop2 = stop.clone();
    app.listen("alarms", move |_| {
        // A task, not this thread: the sender holds the alarm lock, and the menu waits for the main thread, which may wait for that lock.
        let item = stop2.clone();
        tauri::async_runtime::spawn(async move {
            let _ = item.set_enabled(alarms::RINGING.load(std::sync::atomic::Ordering::SeqCst));
        });
    });
    // A change in the Settings panel ticks the tray items too.
    let (v2, a2) = (voice.clone(), auto.clone());
    app.listen("settings", move |ev| {
        let p = ev.payload();
        let _ = v2.set_checked(p.contains("\"voice\":true"));
        let _ = a2.set_checked(p.contains("\"autostart\":true"));
    });
    let item = sp_item.clone();
    let sp_on = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(spotify::is_connected(app)));
    let flag = sp_on.clone();
    let sp_shown = sp_on.clone(); // what the tray item says, for its click
    app.listen("spotify-status", move |ev| {
        let on = ev.payload().contains("\"connected\":true");
        flag.store(on, std::sync::atomic::Ordering::Relaxed);
        let _ = item.set_text(sp_label(on));
    });
    // A new language relabels the menu.
    let (m_set, m_auto, m_voice, m_sp, m_upd, m_quit, m_stop) = (set.clone(), auto.clone(), voice.clone(), sp_item.clone(), upd.clone(), quit.clone(), stop.clone());
    app.listen("lang-changed", move |_| {
        let _ = m_set.set_text(tr("Settings…", "Настройки…", "Parametrlər…"));
        let _ = m_auto.set_text(tr("Start with Windows", "Запуск с Windows", "Windows ilə başlat"));
        let _ = m_voice.set_text(tr("Greeting voice", "Голосовое приветствие", "Səsli salamlama"));
        let _ = m_sp.set_text(sp_label(sp_on.load(std::sync::atomic::Ordering::Relaxed)));
        let _ = m_upd.set_text(tr("Check for updates", "Проверить обновления", "Yeniləmələri yoxla"));
        let _ = m_quit.set_text(tr("Quit Mimi", "Выйти из Mimi", "Mimidən çıx"));
        let _ = m_stop.set_text(stop_label());
    });
    let mut tray = TrayIconBuilder::with_id("mimi").tooltip(if trial::ON { "Mimi TRIAL 1.2" } else { "Mimi" }).menu(&menu);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(move |app, ev| match ev.id().as_ref() {
        "quit" => app.exit(0),
        "stop_alarm" => alarms::stop_all(),
        "settings" => {
            let _ = app.emit("open-settings", ());
        }
        "voice" => {
            let _ = voice.set_checked(greeting::toggle(app));
            settings::changed(app);
        }
        "update" => {
            let (app, upd) = (app.clone(), upd.clone());
            let _ = upd.set_text(tr("Checking…", "Проверяю…", "Yoxlanılır…"));
            tauri::async_runtime::spawn(async move {
                let text = match updater::check(&app).await {
                    Ok(Some(v)) => match lang::code() {
                        "ru" => format!("Обновление {v} готово: открой Mimi"),
                        "az" => format!("Yeniləmə {v} hazırdır: Mimi pəncərəsini açın"),
                        _ => format!("Update {v} ready: open Mimi"),
                    },
                    Ok(None) => {
                        let v = app.package_info().version.to_string();
                        match lang::code() {
                            "ru" => format!("Mimi {v} — это последняя версия"),
                            "az" => format!("Mimi {v}: ən son versiyadır"),
                            _ => format!("Mimi {v} is up to date"),
                        }
                    }
                    Err(_) => tr("Update check failed: try later", "Не удалось проверить: попробуй позже", "Yoxlama alınmadı: sonra cəhd edin").into(),
                };
                let _ = upd.set_text(text);
            });
        }
        "spotify" => {
            if spotify::is_connected(app) {
                // An old label (the file was held at start) says "Connect": that click must not sign the owner out.
                if !sp_shown.load(std::sync::atomic::Ordering::Relaxed) {
                    let _ = app.emit("spotify-status", spotify::spotify_status(app.clone()));
                } else if let Err(e) = spotify::logout(app, &app.state::<spotify::Spotify>()) {
                    let _ = app.emit("spotify-error", e);
                }
            } else {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = spotify::connect(app.clone()).await {
                        let _ = app.emit("spotify-error", e);
                    }
                });
            }
        }
        "autostart" if !trial::ON => {
            let al = app.autolaunch();
            let on = al.is_enabled().unwrap_or(false);
            // A dev build must never put target\debug\mimi.exe into Windows startup.
            let res = if on { al.disable() } else if cfg!(debug_assertions) { Ok(()) } else { al.enable() };
            if let Err(e) = &res {
                eprintln!("mimi: autostart change failed: {e}");
            }
            let now = al.is_enabled().unwrap_or(on);
            if res.is_ok() && let Ok(dir) = app.path().app_config_dir() {
                installdir::intent_set(&dir, !on);
            }
            let _ = auto.set_checked(now);
            settings::changed(app);
        }
        _ => {}
    })
    .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let context = tauri::generate_context!();
    if trial::wrong_identifier(&context.config().identifier) {
        eprintln!("mimi: a trial build needs the trial config; nothing was opened");
        return; // before any file, credential or registry access
    }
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
        .manage(gcal::Gcal::default())
        .manage(shelf::Shelf::default())
        .invoke_handler(tauri::generate_handler![
            media_control,
            system::set_click_through,
            system::is_fullscreen,
            audio::test_mute,
            media::media_now,
            pageprefs::page_prefs_save,
            media::media_position,
            lang::lang_os,
            lang::lang_set,
            audio::volume_step,
            audio::volume_get,
            audio::volume_set,
            lyrics::lyrics,
            alarms::cmd::alarms_list,
            alarms::cmd::alarm_add,
            alarms::cmd::alarm_done,
            alarms::cmd::alarm_delete,
            alarms::cmd::alarm_snooze,
            alarms::gsync::alarm_gsync,
            #[cfg(any(debug_assertions, feature = "testhooks"))]
            alarms::gsync::alarm_gprobe,
            alarms::cmd::alarm_update,
            alarms::cmd::alarm_set_off,
            calendar::watch::calink_start,
            calendar::watch::calink_stop,
            calendar::watch::calink_reject,
            calendar::watch::calink_paste,
            calendar::watch::calink_open,
            calendar::watch::calink_connect,
            calendar::watch::calink_remove,
            calendar::calendar_status,
            meeting::meeting_join,
        meeting::meetings_list,
            pick::pick_start,
            pick::pick_cancel,
            breaks::breaks_enable,
            breaks::breaks_taken,
            pcstate::pc_now,
            pcstate::pc_enable,
            sysmon::sysmon_start,
            sysmon::sysmon_stop,
            activity::yawn_enable,
            winwatch::winwatch_enable,
            focus::focus_status,
            focus::focus_start,
            focus::focus_stop,
            focus::focus_reset,
            todo::today_load,
            todo::today_save,
            grow::grow_status,
            grow::grow_wear,
            grow::grow_seen,
            grow::grow_welcome_done,
            stats::stats_brief,
            stats::stats_recap,
            stats::stats_today,
            stats::stats_ack,
            ask::ask_start,
            ask::ask_cancel,
            ask::ask_gen,
            ask::ask_status,
            ask::ask_config,
            ask::ask_set,
            ask::ask_key_clear,
            ask::ask_reset,
            weather::weather_now,
            weather::weather_place,
            weather::weather_set,
            weather::weather_clear,
            weather::geo::weather_search,
            weather::geo::weather_locate,
            tour::tour_due,
            tour::tour_done,
            whatsnew::whats_new,
            gcal::gcal_status,
            gcal::gcal_login,
            gcal::gcal_logout,
            gcal::gcal_create,
            gcal::gcal_open_page,
            gcal::gcal_open_link,
            spotify::spotify_status,
            status::status_now,
            sleep::sleep_timer_set,
            sleep::sleep_timer_now,
            spotify::spotify_login,
            spotify::spotify_logout,
            spotify::spotify_set_client,
            spotify::spotify_dashboard,
            spotify::spotify_web_open,
            updater::update_pending,
            updater::update_status,
            updater::update_install,
            updater::update_download_page,
            greeting::greeting,
            settings::settings_get,
            settings::settings_set,
            updater::update_check,
            spotify::spotify_api,
            convert::convert_file,
            convert::convert_browse,
            convert::convert_open,
            shelf::shelf_list,
            shelf::shelf_delete,
            shelf::shelf_pin,
            shelf::shelf_convert,
            shelf::shelf_open,
            shelf::shelf_drag,
            shelf::shelf_enable,
            shelf::notes::shelf_add_note,
            quicknote::note_release,
            shelf::ocr::shelf_ocr,
            shelf::ocr::shelf_ocr_fix,
            shelf::clip::clipboard_write,
            shelf::beam::cmd::beam_adapters,
            shelf::beam::cmd::beam_start,
            shelf::beam::cmd::beam_stop,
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
            cursor::spawn(app.handle().clone(), win.clone());
            #[cfg(any(debug_assertions, feature = "testhooks"))]
            testemits::spawn(app.handle(), &win);
            system::spawn_fullscreen_watch(win);
            audio::spawn(app.handle().clone());
            alarms::spawn(app.handle());
            calendar::spawn(app.handle());
            status::spawn(app.handle().clone());
            tour::spawn(app.handle()); // before the page asks, and before the greeting writes its marker
            whatsnew::spawn(app.handle());
            weather::spawn(app.handle());
            ask::spawn(app.handle());
            shelf::spawn(app.handle().clone());
            breaks::spawn(app.handle().clone());
            pcstate::spawn(app.handle().clone());
            stats::spawn(app.handle());
            focus::spawn(app.handle());
            todo::spawn(app.handle());
            activity::spawn_return(app.handle().clone());
            media::spawn(app.handle().clone(), rx);
            sleep::spawn(app.handle().clone(), sleep_tx);
            autostart_default(app.handle());
            lang::load(app.handle());
            build_tray(app.handle())?;
            spotify::watch_held(app.handle()); // after the tray: its listener updates the label
            updater::spawn(app.handle()); // after autostart_default: the tick shows the real state
            register_hotkey(app.handle());
            quicknote::spawn_test(app.handle());
            pick::spawn_test(app.handle());
            Ok(())
        })
        .build(context)
        .expect("error while building Mimi")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                flush_waiting(app);
                shelf::beam::cmd::shutdown(); // closes a phone link that is still open
                audio::restore_blocking(std::time::Duration::from_millis(300)); // a Quit during a ring gives the volume back
            }
        });
}
