//! The tray icon and its menu: the same entries in the same order as the Tauri app, in three languages.
//! The menu is built from the [`Model`] each time it opens, so a new language or state needs no relabel.
//! One thread owns the icon and its hidden window. A left or right click opens the menu, as before.

use std::sync::{Arc, Mutex};

mod win;
pub use win::{Notify, Tray};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    /// Stops every ringing alarm (`alarms::stop_all`).
    StopAlarm,
    Settings,
    Voice,
    /// Turn Spotify on or off, by [`Model::spotify`].
    Spotify,
    Autostart,
    /// Set [`Update::Checking`], check, then set the result.
    Update,
    Quit,
}

/// The text of "Check for updates" after the last check from the menu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Update {
    #[default]
    Idle,
    Checking,
    /// A new version waits.
    Ready(String),
    /// The running version is the newest one.
    Latest(String),
    Failed,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Model {
    /// "Stop alarm" is enabled only while an alarm rings.
    pub ringing: bool,
    pub autostart: bool,
    pub voice: bool,
    /// True when Spotify is connected.
    pub spotify: bool,
    pub update: Update,
    /// This build has no updater yet: "Check for updates" is greyed.
    pub update_off: bool,
    /// This build plays no greeting yet: "Greeting voice" is greyed; the tick still shows the saved choice.
    pub voice_off: bool,
    /// Only an installed Mimi may change "Start with Windows": greyed elsewhere.
    pub autostart_off: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub cmd: Cmd,
    pub label: String,
    pub enabled: bool,
    pub checked: bool,
}

/// The menu for a model, in "en", "ru" or "az" (`mimi_core::lang::code`).
pub fn items(m: &Model, lang: &str) -> Vec<Item> {
    let tr = |en: &str, ru: &str, az: &str| -> String {
        match lang {
            "ru" => ru,
            "az" => az,
            _ => en,
        }
        .to_string()
    };
    let item = |cmd, label: String| Item { cmd, label, enabled: true, checked: false };
    let spotify = if m.spotify { tr("Disconnect Spotify", "Отключить Spotify", "Spotify: əlaqəni kəs") } else { tr("Connect Spotify", "Подключить Spotify", "Spotify: qoşul") };
    let update = match &m.update {
        Update::Idle => tr("Check for updates", "Проверить обновления", "Yeniləmələri yoxla"),
        Update::Checking => tr("Checking…", "Проверяю…", "Yoxlanılır…"),
        Update::Ready(v) => tr(&format!("Update {v} ready: open Mimi"), &format!("Обновление {v} готово: открой Mimi"), &format!("Yeniləmə {v} hazırdır: Mimi pəncərəsini açın")),
        Update::Latest(v) => tr(&format!("Mimi {v} is up to date"), &format!("Mimi {v} — это последняя версия"), &format!("Mimi {v}: ən son versiyadır")),
        Update::Failed => tr("Update check failed: try later", "Не удалось проверить: попробуй позже", "Yoxlama alınmadı: sonra cəhd edin"),
    };
    vec![
        Item { enabled: m.ringing, ..item(Cmd::StopAlarm, tr("Stop alarm", "Остановить будильник", "Zəngli saatı dayandır")) },
        item(Cmd::Settings, tr("Settings…", "Настройки…", "Parametrlər…")),
        Item { checked: m.autostart, enabled: !m.autostart_off, ..item(Cmd::Autostart, tr("Start with Windows", "Запуск с Windows", "Windows ilə başlat")) },
        Item { checked: m.voice, enabled: !m.voice_off, ..item(Cmd::Voice, tr("Greeting voice", "Голосовое приветствие", "Səsli salamlama")) },
        item(Cmd::Spotify, spotify),
        Item { enabled: !m.update_off, ..item(Cmd::Update, update) },
        item(Cmd::Quit, tr("Quit Mimi", "Выйти из Mimi", "Mimidən çıx")),
    ]
    .into_iter()
    // What this build cannot do is not shown. "Stop alarm" stays grey until a ring.
    .filter(|i| i.enabled || i.cmd == Cmd::StopAlarm)
    .collect()
}

/// The icon picture: straight RGBA, `width * height * 4` bytes, top row first.
pub struct Icon {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

type Shared = Arc<Mutex<Model>>;

fn lock(m: &Shared) -> std::sync::MutexGuard<'_, Model> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_has_the_old_entries_in_the_old_order() {
        let m = Model { ringing: false, autostart: true, voice: false, spotify: false, update: Update::Idle, ..Default::default() };
        let v = items(&m, "en");
        let labels: Vec<&str> = v.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, ["Stop alarm", "Settings…", "Start with Windows", "Greeting voice", "Connect Spotify", "Check for updates", "Quit Mimi"]);
        assert!(!v[0].enabled && v[2].checked && !v[3].checked && v[2].enabled && v[5].enabled);
        let off = items(&Model { update_off: true, autostart_off: true, voice_off: true, voice: true, ..Default::default() }, "en");
        let shown: Vec<Cmd> = off.iter().map(|i| i.cmd).collect();
        assert_eq!(shown, [Cmd::StopAlarm, Cmd::Settings, Cmd::Spotify, Cmd::Quit], "what cannot be done is not shown");
        assert_eq!(items(&Model { ringing: true, spotify: true, ..m }, "en")[4].label, "Disconnect Spotify");
    }

    #[test]
    fn three_languages_and_update_texts() {
        let m = Model { update: Update::Ready("1.3.0".into()), ..Default::default() };
        assert_eq!(items(&m, "ru")[5].label, "Обновление 1.3.0 готово: открой Mimi");
        assert_eq!(items(&m, "az")[6].label, "Mimidən çıx");
        assert_eq!(items(&Model { update: Update::Latest("1.2.0".into()), ..m }, "de")[5].label, "Mimi 1.2.0 is up to date");
    }
}
