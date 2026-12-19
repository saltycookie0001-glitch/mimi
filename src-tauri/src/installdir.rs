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
