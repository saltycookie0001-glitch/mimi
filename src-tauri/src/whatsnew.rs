//! "What's new": the first start after the version changed shows a short notice.
//! The last version that ran is kept in the config folder (last-version, plain text).

use serde::Serialize;
use std::path::Path;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

/// Was this an install that ran before? Read at start, before the greeting writes its marker.
static EXISTING: OnceLock<bool> = OnceLock::new();

pub fn spawn(app: &AppHandle) {
    if let Ok(d) = app.path().app_config_dir() {
        let _ = EXISTING.set(crate::tour::existing_install(&d));
    }
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Updated {
    from: String,
    to: String,
}

/// "0.2.7" -> (0, 2, 7). A pre-release or build suffix is ignored. Anything else is not a version.
fn parse(v: &str) -> Option<(u32, u32, u32)> {
    let core = v.trim().split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u32>().ok());
    let t = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(t)
}

/// Remembers `current` and says what changed: Some(previous version) when a notice is due.
/// A missing file is a fresh install (None), or an install older than this feature when `upgraded_install`
/// (then from "0.0.0"). The same version or a downgrade is silent, and a downgrade keeps the higher version on file.
fn swap(dir: &Path, current: &str, upgraded_install: bool) -> Option<String> {
    let file = dir.join("last-version");
    let prev = std::fs::read_to_string(&file).ok().filter(|t| parse(t).is_some()).map(|t| t.trim().to_string());
    let newer = match &prev {
        None => true,
        Some(p) => parse(current)? > parse(p)?,
    };
    if newer {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&file, current);
    }
    match prev {
        None => upgraded_install.then(|| "0.0.0".to_string()),
        Some(p) => newer.then_some(p),
    }
}

/// Some({from, to}) once per new version; the page shows the notice.
#[tauri::command]
pub fn whats_new(app: AppHandle) -> Option<Updated> {
    if cfg!(debug_assertions) {
        return None; // dev runs must not rewrite the marker
    }
    let dir = app.path().app_config_dir().ok()?;
    let to = app.package_info().version.to_string();
    let from = swap(&dir, &to, EXISTING.get().copied().unwrap_or(false))?;
    Some(Updated { from, to })
}

#[cfg(test)]
mod tests {
    use super::{parse, swap};

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mimi-whatsnew-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn parses_versions() {
        assert_eq!(parse("0.2.7\n"), Some((0, 2, 7)));
        assert_eq!(parse("1.0.0-beta.1"), Some((1, 0, 0)));
        for bad in ["", "abc", "1.2", "1.2.3.4", "1..3", "-1.2.3"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn swap_cases() {
        let d = tmp("a");
        assert_eq!(swap(&d, "0.2.7", false), None, "fresh install");
        assert_eq!(std::fs::read_to_string(d.join("last-version")).unwrap(), "0.2.7");
        assert_eq!(swap(&d, "0.2.7", true), None, "same version");
        assert_eq!(swap(&d, "0.2.8", true).as_deref(), Some("0.2.7"), "upgrade");
        assert_eq!(swap(&d, "0.2.7", true), None, "downgrade is silent");
        assert_eq!(std::fs::read_to_string(d.join("last-version")).unwrap(), "0.2.8", "the higher version stays on file");
        assert_eq!(swap(&d, "0.2.9", true).as_deref(), Some("0.2.8"));
        let g = tmp("b");
        assert_eq!(swap(&g, "0.2.7", true).as_deref(), Some("0.0.0"), "installed before this feature");
        let x = tmp("c");
        std::fs::create_dir_all(&x).unwrap();
        std::fs::write(x.join("last-version"), "garbage").unwrap();
        assert_eq!(swap(&x, "0.2.7", false), None, "garbage counts as missing");
        assert_eq!(std::fs::read_to_string(x.join("last-version")).unwrap(), "0.2.7");
        for p in [d, g, x] {
            let _ = std::fs::remove_dir_all(p);
        }
    }
}
