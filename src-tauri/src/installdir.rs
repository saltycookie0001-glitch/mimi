//! Only an installed Mimi may write the Windows Run key. A dev, test or portable copy that did so moved the
//! owner's "Start with Windows" entry to a test exe (seen at 0.2.13 and with the testhooks builds).
use std::path::Path;

/// True when `dir` is where an installer puts Mimi: `%LOCALAPPDATA%\Mimi` (the setup.exe) or under
/// `Program Files` (the msi). Compared without case.
pub fn is_install_dir(dir: &str, local_app_data: &str, program_files: &[&str]) -> bool {
    let norm = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let dir = norm(dir);
    dir == norm(&Path::new(local_app_data).join("Mimi").to_string_lossy())
        || program_files.iter().filter(|p| !p.is_empty()).any(|p| dir == norm(p) || dir.starts_with(&(norm(p) + "\\")))
}

/// What to do with the HKCU Run value at start.
#[derive(Debug, PartialEq, Eq)]
pub enum RunAction {
    Leave,
    Write,
}

/// Run-key self-repair: an update by `setup.exe /S` (no /UPDATE) runs the old uninstaller, which deletes the
/// Run value. Write it when the setting is on and the value is missing or names another exe. `current` is the
/// Run value ("\"path\" --autostart"), empty when missing. A user who turned it off is never switched on.
pub fn run_key_action(wanted: bool, current: &str, exe: &str) -> RunAction {
    let norm = |s: &str| s.trim().replace('/', "\\").to_lowercase();
    let cur = current.trim();
    let target = match cur.strip_prefix('"') {
        Some(rest) => norm(rest.split('"').next().unwrap_or("")),
        None => norm(cur.split(" --").next().unwrap_or("")),
    };
    if wanted && (target.is_empty() || target != norm(exe)) { RunAction::Write } else { RunAction::Leave }
}

/// The owner's last choice for "Start with Windows" ("on" or "off"). The Run value alone cannot tell "off" from
/// "deleted by the installer". Only an installed release exe may touch the file: a dev or test copy shares the
/// same config folder.
const INTENT_FILE: &str = "autostart-intent";

pub fn intent_get(dir: &Path) -> Option<bool> {
    std::fs::read_to_string(dir.join(INTENT_FILE)).ok().map(|s| s.trim() == "on")
}

pub fn intent_set(dir: &Path, on: bool) {
    if cfg!(debug_assertions) || !running_installed() {
        return;
    }
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(INTENT_FILE), if on { "on" } else { "off" });
}

/// True when the running exe sits in an install folder.
pub fn running_installed() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let Some(dir) = exe.parent().map(|d| d.to_string_lossy().into_owned()) else { return false };
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    is_install_dir(&dir, &env("LOCALAPPDATA"), &[&env("ProgramFiles"), &env("ProgramFiles(x86)")])
}

#[cfg(test)]
mod tests {
    use super::*;

    const PF: [&str; 2] = ["C:\\Program Files", "C:\\Program Files (x86)"];

    #[test]
    fn install_folders_may_write_the_run_key() {
        let local = "C:\\Users\\User\\AppData\\Local";
        assert!(is_install_dir("C:\\Users\\User\\AppData\\Local\\Mimi", local, &PF));
        assert!(is_install_dir("c:\\users\\user\\appdata\\local\\mimi\\", local, &PF), "case and a trailing slash");
        assert!(is_install_dir("C:\\Program Files\\Mimi", local, &PF));
    }

    const EXE: &str = "C:\\Users\\User\\AppData\\Local\\Mimi\\mimi.exe";

    #[test]
    fn run_key_is_written_only_when_wanted_and_missing_or_wrong() {
        let ok = "\"C:\\Users\\User\\AppData\\Local\\Mimi\\mimi.exe\" --autostart";
        assert_eq!(run_key_action(true, "", EXE), RunAction::Write, "missing");
        assert_eq!(run_key_action(true, "  ", EXE), RunAction::Write, "blank");
        assert_eq!(run_key_action(true, "\"C:\\x\\mimi_emit.exe\" --autostart", EXE), RunAction::Write, "test exe");
        assert_eq!(run_key_action(true, "C:\\Users\\User\\AppData\\Local\\Mimi2\\mimi.exe", EXE), RunAction::Write, "other folder");
        assert_eq!(run_key_action(true, ok, EXE), RunAction::Leave, "correct");
        assert_eq!(run_key_action(true, &ok.to_uppercase(), EXE), RunAction::Leave, "case");
        assert_eq!(run_key_action(true, "C:/Users/User/AppData/Local/Mimi/mimi.exe --autostart", EXE), RunAction::Leave, "unquoted, slashes");
        assert_eq!(run_key_action(false, "", EXE), RunAction::Leave, "off stays off");
        assert_eq!(run_key_action(false, "\"C:\\x\\mimi.exe\"", EXE), RunAction::Leave, "off never writes");
    }

    #[test]
    fn intent_file_round_trip() {
        let dir = std::env::temp_dir().join("mimi-intent-test");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(intent_get(&dir), None);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(INTENT_FILE), "off\n").unwrap();
        assert_eq!(intent_get(&dir), Some(false));
        std::fs::write(dir.join(INTENT_FILE), "on").unwrap();
        assert_eq!(intent_get(&dir), Some(true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_and_dev_copies_may_not() {
        let local = "C:\\Users\\User\\AppData\\Local";
        assert!(!is_install_dir("C:\\Users\\User\\Desktop\\Mimi_Dynamic_island\\mimi\\src-tauri\\target\\release", local, &PF));
        assert!(!is_install_dir("C:\\Users\\User\\AppData\\Local\\Temp\\claude\\scratchpad", local, &PF));
        assert!(!is_install_dir("C:\\Users\\User\\AppData\\Local\\Mimi2", local, &PF), "a sibling folder");
        assert!(!is_install_dir("C:\\Program Files Evil\\Mimi", local, &PF));
        assert!(!is_install_dir("C:\\x", "", &["", ""]), "empty roots match nothing");
    }
}
