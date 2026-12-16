//! First-start tour: shown on a fresh install only, until finished or skipped.
//! Markers in the config folder: `tour-pending` (a fresh install started it), `tour-seen` (done).

use std::{path::{Path, PathBuf}, sync::OnceLock};
use tauri::{AppHandle, Manager};

/// Decided at start (before the greeting writes its own marker): show the tour in this run?
static DUE: OnceLock<bool> = OnceLock::new();

/// An install that ran before this start: the greeting marker, or the Start-with-Windows marker (written at the first
/// start of an installed Mimi, also when the greeting voice is off).
pub(crate) fn existing_install(dir: &Path) -> bool {
    dir.join("greeted").exists() || dir.join("autostart-default-done").exists()
}

#[derive(Debug, PartialEq)]
enum Plan {
    Show,
    MarkSeen,
    Nothing,
}

/// A fresh install gets the tour, and again at the next start if it quit before the end (pending).
/// An existing install never gets it by itself.
fn decide(existing: bool, seen: bool, pending: bool) -> Plan {
    if seen {
        Plan::Nothing
    } else if pending || !existing {
        Plan::Show
    } else {
        Plan::MarkSeen
    }
}

fn dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok()
}

fn touch(d: &Path, name: &str) {
    let _ = std::fs::create_dir_all(d);
    let _ = std::fs::write(d.join(name), "");
}

pub fn spawn(app: &AppHandle) {
    let Some(d) = dir(app) else { return };
    let plan = decide(existing_install(&d), d.join("tour-seen").exists(), d.join("tour-pending").exists());
    match plan {
        Plan::Show => touch(&d, "tour-pending"),
        Plan::MarkSeen => touch(&d, "tour-seen"),
        Plan::Nothing => {}
    }
    let _ = DUE.set(plan == Plan::Show);
}

/// True in a run that shows the tour, until it is finished or skipped.
#[tauri::command]
pub fn tour_due(app: AppHandle) -> bool {
    DUE.get().copied().unwrap_or(false) && dir(&app).is_some_and(|d| !d.join("tour-seen").exists())
}

#[tauri::command]
pub fn tour_done(app: AppHandle) {
    if let Some(d) = dir(&app) {
        touch(&d, "tour-seen");
        let _ = std::fs::remove_file(d.join("tour-pending"));
    }
}

#[cfg(test)]
mod tests {
    use super::{Plan, decide};

    #[test]
    fn only_a_fresh_install_gets_the_tour() {
        assert_eq!(decide(false, false, false), Plan::Show, "fresh install");
        assert_eq!(decide(false, false, true), Plan::Show);
        assert_eq!(decide(true, false, true), Plan::Show, "a fresh install that quit before the end shows it again");
        assert_eq!(decide(true, false, false), Plan::MarkSeen, "existing install: never by itself");
        assert_eq!(decide(false, true, false), Plan::Nothing, "already seen");
        assert_eq!(decide(true, true, true), Plan::Nothing);
    }
}
