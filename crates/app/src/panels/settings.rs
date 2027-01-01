//! Settings: the language, the volume, "Start with Windows", the shelf watcher, the weather place, the focus timer, the
//! colour and the break reminder. The calendar rows belong to the meeting panel. The other rows say that they are not available.

use super::shelf::testing;
use super::{Ctx, Def, focus, job, shelf, spotify, update};
use crate::backend::{Backend, Pref};
use crate::events::{self, Ev};
use crate::host::Sig;
use crate::log::note;
use crate::notice;
use crate::theme::{THEMES, color};
use crate::{PanelWindow, SettingsData};
use mimi_core::{async_runtime, audio, breaks, weather};
use mimi_shell::autostart::Autostart;
use mimi_shell::winwatch;
use serde_json::Value;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub const DEF: Def = Def { start, wire, fill, event, hold, closed, card, ..Def::NONE };

/// A click outside keeps Settings open while the city field of the weather set-up is there.
fn hold() -> bool {
    CITY_OPEN.get()
}

/// The id of the break card.
const BREAK: &str = "break";

thread_local! {
    /// The rows of the last city search.
    static FOUND: RefCell<Value> = const { RefCell::new(Value::Null) };
    /// The volume was asked for since the panel showed; the answer not yet put into the window.
    static ASKED: Cell<bool> = const { Cell::new(false) };
    static VOLUME: Cell<Option<f32>> = const { Cell::new(None) };
    static CITY_OPEN: Cell<bool> = const { Cell::new(false) };
}

/// A test run neither counts the use of the PC nor touches the owner's volume. MIMI_BREAK_TEST: the core's test hook.
fn start(backend: &Backend) {
    if !testing() || (cfg!(debug_assertions) && std::env::var_os("MIMI_BREAK_TEST").is_some()) {
        breaks::breaks_enable(backend.saved_breaks());
        breaks::spawn(backend.emit.clone());
    }
}

fn closed() {
    CITY_OPEN.set(false);
    ASKED.set(false);
}

/// The core says a break is due and Mimi is closed: the card, and the count starts again.
// ponytail: one still card for 20 s; mimi-1.2 counts down, blinks slowly and ends with "Eyes rested!".
pub fn break_due() {
    notice::post("settings", BREAK);
    breaks::breaks_taken();
}

fn card(_: &PanelWindow, ctx: &Ctx, id: &str) -> Option<notice::Card> {
    let text = match Backend::words(ctx.lang) {
        1 => "Посмотри вдаль · 20 с",
        2 => "Uzağa baxın · 20 san",
        _ => "Look at something far away · 20 s",
    };
    (id == BREAK).then(|| notice::Card { text: text.into(), keys: Vec::new(), secs: Some(20) })
}

/// None: the entry is as asked already, nothing was saved. fill() puts the switch back after a failed write, and that
/// second call must not take the warning away.
fn change(enabled: bool, on: bool, set: impl FnOnce() -> Result<(), String>) -> Option<Result<(), String>> {
    (enabled != on).then(set)
}

/// The switch of Settings and of the tray.
pub fn set_autostart(backend: &Backend, on: bool) {
    let made = Autostart::system().map_or_else(|e| Some(Err(e)), |a| change(a.is_enabled(), on, || a.set(&backend.dir, on)));
    let Some(result) = made else { return };
    if let Err(e) = &result {
        note!("start with Windows not changed: {e}");
    }
    backend.saved(Pref::Autostart, result.is_ok());
}

/// 0 to 100 on its own thread; the answer arrives as the event "set-volume".
pub(super) fn volume(set: Option<f32>) {
    if testing() {
        note!("test: volume {set:?}");
        let level = set.unwrap_or(42.0);
        let _ = slint::invoke_from_event_loop(move || events::push(Ev::Core("set-volume".into(), level.into())));
        return;
    }
    async_runtime::spawn(async move {
        let level = match set {
            Some(v) => audio::volume_set(v / 100.0).await,
            None => audio::volume_get().await,
        };
        let level = level.map_or(-1.0, |v| v * 100.0);
        let _ = slint::invoke_from_event_loop(move || events::push(Ev::Core("set-volume".into(), level.into())));
    });
}

fn wire(ui: &PanelWindow) {
    FOUND.take();
    ASKED.set(false);
    CITY_OPEN.set(false);
    let data = ui.global::<SettingsData>();
    data.on_lang(|choice| events::push(Ev::Lang(choice)));
    data.on_pick_theme(|i| events::push(Ev::Theme(i.max(0) as usize)));
    data.set_swatches(ModelRc::new(VecModel::from(THEMES.iter().map(|t| color(t.swatch)).collect::<Vec<_>>())));
    data.set_swatch_names(ModelRc::new(VecModel::from(THEMES.iter().map(|t| t.name.into()).collect::<Vec<SharedString>>())));
    data.on_set_autostart(|on| {
        job(move |ctx| {
            set_autostart(ctx.backend, on);
            events::push(Ev::Host(Sig::Refresh));
        });
    });
    data.on_set_glance(|on| {
        job(move |ctx| {
            // fill() puts the switch back after a failed write: that second call must not take the warning away.
            if on != ctx.backend.saved_glance() {
                ctx.backend.save_glance(on);
                // A test run has the hook too: it only reads which window appeared.
                winwatch::enable(ctx.backend.saved_glance());
            }
        });
    });
    data.on_set_breaks(|on| {
        job(move |ctx| {
            breaks::breaks_enable(on);
            ctx.backend.save_breaks(on);
        });
    });
    data.on_set_volume(|v| volume(Some(v)));
    data.on_spotify_key(|| {
        spotify::want_steps();
        events::push(Ev::Open("spotify".into()));
    });
    data.on_watch_shelf(|on| job(move |ctx| shelf::set_watch(ctx.backend, on)));
    data.on_weather_editing(|open| CITY_OPEN.set(open));
    data.on_search(|city| search(city.into()));
    data.on_pick(|row| job(move |ctx| pick(ctx.backend, row)));
    data.on_weather_off(|| job(|ctx| ctx.backend.saved(Pref::Place, weather::weather_clear(&ctx.backend.emit))));
    data.on_update_key(|| job(update::line_tap));
}

fn fill(ui: &PanelWindow, ctx: &Ctx) {
    let data = ui.global::<SettingsData>();
    data.set_lang_choice(ctx.lang);
    data.set_theme(ctx.theme as i32);
    data.set_shelf_watch(mimi_core::shelf::shelf_watching());
    let autostart = Autostart::system().ok().filter(|a| a.may_change());
    data.set_autostart_available(autostart.is_some());
    data.set_autostart(autostart.is_some_and(|a| a.is_enabled()));
    data.set_breaks(ctx.backend.saved_breaks());
    data.set_glance(ctx.backend.saved_glance());
    data.set_spotify(spotify::glance().2);
    // Every panel is filled, open or not: the volume is asked for only while Settings shows.
    let shows = crate::panels::index("settings").is_some_and(|i| i as i32 == ui.get_page());
    if shows && !ASKED.replace(true) {
        volume(None);
    }
    if let Some(v) = VOLUME.take() {
        data.set_volume(v);
    }
    data.set_version(format!("Mimi {}", crate::backend::VERSION).into());
    let row = update::line(ui);
    data.set_update_sub(row.sub.into());
    data.set_update_chip(row.chip);
    data.set_update_main(row.main);
    data.set_update_on(row.enabled);
    data.set_update_top(row.top);
    // The two Focus rows show the Focus panel's own data.
    (focus::DEF.fill)(ui, ctx);
    super::meeting::shared(ui, ctx);
    data.set_unsaved(ctx.backend.unsaved() || focus::length_unsaved());
    data.set_weather_place(weather::weather_place().map_or_else(String::new, |(name, _)| name).into());
    let places: Vec<SharedString> = FOUND.with_borrow(rows).into_iter().map(Into::into).collect();
    data.set_places(ModelRc::new(VecModel::from(places)));
}

fn event(name: &str, value: &Value) {
    match name {
        "found" => FOUND.set(value.clone()),
        "set-volume" => VOLUME.set(value.as_f64().map(|v| v as f32)),
        _ => {}
    }
}

/// Searches on its own thread (network); the answer arrives as the event "found". Only the typed name goes out.
fn search(city: String) {
    static LATEST: AtomicU32 = AtomicU32::new(0);
    let mine = LATEST.fetch_add(1, Relaxed) + 1;
    std::thread::spawn(move || {
        let found = weather::geo::weather_search(city).ok().and_then(|f| serde_json::to_value(f).ok()).unwrap_or_default();
        // A late answer to an older search must not replace a newer one.
        if LATEST.load(Relaxed) == mine {
            let _ = slint::invoke_from_event_loop(move || events::push(Ev::Core("found".into(), found)));
        }
    });
}

/// Takes one row of the last search as the weather place.
fn pick(backend: &Backend, row: i32) {
    let found = FOUND.with_borrow(|f| f[row.max(0) as usize].clone());
    let (Some(lat), Some(lon), Some(name)) = (found["lat"].as_f64(), found["lon"].as_f64(), found["name"].as_str()) else { return };
    // ponytail: Celsius only; mimi-1.2 picks Fahrenheit by the Windows region (US, LR, MM).
    let result = weather::weather_set(&backend.emit, lat, lon, name.to_owned(), "c".to_owned());
    if let Err(e) = &result {
        note!("weather place not saved: {e}");
    }
    backend.saved(Pref::Place, result.is_ok());
}

/// One line per found place: name, region, country.
fn rows(found: &Value) -> Vec<String> {
    let list = found.as_array().map_or(&[][..], Vec::as_slice);
    list.iter().map(|p| ["name", "admin", "country"].iter().filter_map(|k| p[k].as_str().filter(|s| !s.is_empty())).collect::<Vec<_>>().join(", ")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_switch_put_back_after_a_failed_write_saves_nothing() {
        assert_eq!(change(false, true, || Err("denied".into())), Some(Err("denied".into())));
        assert_eq!(change(false, false, || panic!("nothing to write")), None, "not a success that hides the failure");
    }

    #[test]
    fn the_open_city_field_holds_off_an_outside_click() {
        assert!(!(DEF.hold)());
        CITY_OPEN.set(true);
        assert!((DEF.hold)());
        closed();
        assert!(!(DEF.hold)(), "Esc and the close key end it");
    }

    #[test]
    fn a_found_place_reads_as_one_line() {
        assert_eq!(rows(&json!([{"name": "Baku", "admin": "", "country": "Azerbaijan"}])), ["Baku, Azerbaijan"]);
        assert!(rows(&Value::Null).is_empty());
    }
}
