//! Finds the converter's engines (Pandoc, LibreOffice, ImageMagick, FFmpeg) and installs missing
//! ones with winget. winget ships with Windows 11; every package here is free and comes from its
//! official source. Mimi needs no Python: the routing is in convert/route.rs.

use crate::events::{Emit, send};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The only packages Mimi installs. The page names a tool; it can never pass a package id.
const PKG: &[(&str, &str, &str)] = &[
    ("pandoc", "JohnMacFarlane.Pandoc", "Pandoc"),
    ("libreoffice", "TheDocumentFoundation.LibreOffice", "LibreOffice"),
    ("imagemagick", "ImageMagick.ImageMagick", "ImageMagick"),
    ("ffmpeg", "Gyan.FFmpeg", "FFmpeg"),
];

/// winget exit codes that mean "it is there": 0, no newer version (0x8A15002B), already installed (0x8A150061).
/// Even then the answer is find(): Mimi checks the file.
const WINGET_PRESENT: [i32; 3] = [0, 0x8A15_002B_u32 as i32, 0x8A15_0061_u32 as i32];

#[derive(Serialize, Clone, Default)]
pub struct Tools {
    /// Tool names (as in PKG) that are installed.
    have: Vec<String>,
    winget: bool,
}

pub fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flash
    }
    cmd
}

/// PATH as Windows has it now (machine + user), not as it was when Mimi started:
/// a tool installed a minute ago is found without a restart.
pub fn fresh_path() -> String {
    let mut parts = vec![];
    #[cfg(windows)]
    {
        use w62::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
        parts.push(reg_path(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment"));
        parts.push(reg_path(HKEY_CURRENT_USER, "Environment"));
    }
    parts.push(std::env::var("PATH").unwrap_or_default());
    // No empty folders (a trailing ";"), and never a NUL: it makes Command::spawn fail.
    let folders = parts.iter().flat_map(|p| p.split(';')).map(|s| s.replace('\0', "")).map(|s| s.trim().to_string());
    folders.filter(|s| !s.is_empty()).collect::<Vec<_>>().join(";")
}

#[cfg(windows)]
fn reg_path(root: w62::Win32::System::Registry::HKEY, key: &str) -> String {
    reg_value(root, key, "Path")
}

#[cfg(windows)]
fn reg_value(root: w62::Win32::System::Registry::HKEY, key: &str, name: &str) -> String {
    use w62::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    use w62::core::HSTRING;
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let mut buf = vec![0u16; 32768];
    let mut bytes = (buf.len() * 2) as u32;
    // RRF_RT_REG_SZ also returns REG_EXPAND_SZ values, with %VARS% expanded.
    let r = unsafe { RegGetValueW(root, &key, &name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut bytes)) };
    if r.is_err() {
        return String::new();
    }
    // The size RegGetValueW reports can be longer than the string (a REG_EXPAND_SZ whose %VARS% expand
    // shorter than they are written leaves old bytes after the end): the string ends at the first NUL.
    let end = (bytes as usize / 2).min(buf.len());
    let text = &buf[..end];
    String::from_utf16_lossy(&text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())])
}

/// A HKCU string value, empty when missing (the Run key, installdir.rs).
pub fn run_value(key: &str, name: &str) -> String {
    #[cfg(windows)]
    return reg_value(w62::Win32::System::Registry::HKEY_CURRENT_USER, key, name);
    #[cfg(not(windows))]
    return {
        let _ = (key, name);
        String::new()
    };
}

/// The display name of a tool (as in PKG).
pub fn label(tool: &str) -> &str {
    PKG.iter().find(|(n, ..)| *n == tool).map_or(tool, |(.., l)| l)
}

/// `name.exe` in one of the PATH folders.
fn on_path(name: &str, path: &str) -> Option<PathBuf> {
    path.split(';').map(|d| d.trim().trim_matches('"')).filter(|d| !d.is_empty()).map(|d| Path::new(d).join(format!("{name}.exe"))).find(|p| p.is_file())
}

/// Full path of an engine, or None. By name on PATH first, then the folders its installer uses
/// (winget does not always update PATH for a running program).
pub fn find(tool: &str, path: &str) -> Option<PathBuf> {
    // Never bare "convert": on Windows that is a disk tool. "soffice", not "libreoffice".
    let exe = match tool {
        "libreoffice" => "soffice",
        "imagemagick" => "magick",
        t => t,
    };
    if let Some(p) = on_path(exe, path) {
        return Some(p);
    }
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let (pf, local) = (var("ProgramFiles"), var("LOCALAPPDATA"));
    let mut cands: Vec<PathBuf> = vec![];
    match tool {
        "pandoc" => cands.extend(local.iter().chain(pf.iter()).map(|d| d.join("Pandoc").join("pandoc.exe"))),
        "libreoffice" => cands.extend(pf.iter().map(|d| d.join(r"LibreOffice\program\soffice.exe"))),
        "imagemagick" => {
            let mut dirs: Vec<_> = pf.iter().flat_map(std::fs::read_dir).flatten().flatten().map(|e| e.path()).collect();
            dirs.sort();
            dirs.reverse(); // the newest version name first
            cands.extend(dirs.into_iter().filter(|d| d.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with("imagemagick"))).map(|d| d.join("magick.exe")));
        }
        _ => {}
    }
    // winget's own link folders (portable packages such as FFmpeg).
    cands.extend(local.iter().map(|d| d.join(r"Microsoft\WinGet\Links")).chain(pf.iter().map(|d| d.join(r"WinGet\Links"))).map(|d| d.join(format!("{exe}.exe"))));
    cands.into_iter().find(|p| p.is_file())
}

/// A LaTeX engine is installed: Pandoc can write PDF alone.
pub fn has_latex(path: &str) -> bool {
    ["xelatex", "pdflatex", "lualatex", "tectonic"].iter().any(|n| on_path(n, path).is_some())
}

fn has_winget() -> bool {
    hidden(Command::new("winget").arg("--version")).output().is_ok_and(|o| o.status.success())
}

fn check() -> Tools {
    let path = fresh_path();
    let have = PKG.iter().filter(|(n, ..)| find(n, &path).is_some()).map(|(n, ..)| n.to_string()).collect();
    Tools { have, winget: has_winget() }
}

/// Which converter tools this PC has.
pub async fn convert_tools() -> Tools {
    crate::async_runtime::spawn_blocking(check).await.unwrap_or_default()
}

/// The "conv-setup" payload. The app's serde_json sorts the keys of a json! value.
fn setup_event(name: &str, n: usize, total: usize) -> serde_json::Value {
    let mut v = serde_json::json!({ "name": name, "n": n, "total": total });
    v.sort_all_objects();
    v
}

/// Installs the named tools one by one. Emits "conv-setup" { name, n, total } before each.
/// LibreOffice installs for all users, so Windows may ask for permission (UAC).
pub async fn convert_install(emit: Emit, tools: Vec<String>) -> Result<Tools, String> {
    let picks: Vec<_> = PKG.iter().filter(|(n, ..)| tools.iter().any(|t| t == n)).copied().collect();
    if picks.is_empty() || picks.len() != tools.len() {
        return Err("Unknown tool.".into());
    }
    crate::async_runtime::spawn_blocking(move || {
        if !has_winget() {
            return Err("winget is missing: install \"App Installer\" from the Microsoft Store.".to_string());
        }
        let total = picks.len();
        let mut notes: Vec<(String, Option<i32>, String)> = vec![];
        for (i, (_, id, label)) in picks.iter().enumerate() {
            send(&emit, "conv-setup", &setup_event(label, i + 1, total));
            // No --disable-interactivity: winget before 1.4 rejects it, and then nothing installs.
            let args = ["install", "--id", id, "-e", "--source", "winget", "--silent", "--accept-package-agreements", "--accept-source-agreements"];
            // The exit code is not trusted ("already installed" is not 0): the check below is the answer.
            // At most 20 minutes per tool (a stalled download, an unanswered permission prompt).
            // winget's own words, kept for the error message (written to a file: no pipe can fill up).
            let log = std::env::temp_dir().join(format!("mimi-winget-{}.log", std::process::id()));
            let out = std::fs::File::create(&log).ok();
            let mut cmd = Command::new("winget");
            cmd.args(args).stdin(std::process::Stdio::null());
            if let Some(f) = out.as_ref().and_then(|f| f.try_clone().ok()) {
                cmd.stdout(f);
            }
            if let Some(f) = out {
                cmd.stderr(f);
            }
            if let Ok(mut child) = hidden(&mut cmd).spawn() {
                let end = std::time::Instant::now() + std::time::Duration::from_secs(20 * 60);
                while matches!(child.try_wait(), Ok(None)) && std::time::Instant::now() < end {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
                let _ = child.kill();
                let code = child.wait().ok().and_then(|s| s.code());
                let text = std::fs::read_to_string(&log).unwrap_or_default();
                // The last real line (winget draws progress bars with \r and block characters).
                let line = text.lines().flat_map(|l| l.split('\r')).map(str::trim).rfind(|l| l.chars().any(|c| c.is_alphabetic()) && !l.contains('█') && !l.contains('▒')).unwrap_or("").to_string();
                notes.push((label.to_string(), code, line));
            } else {
                notes.push((label.to_string(), None, "winget did not start".into()));
            }
            let _ = std::fs::remove_file(&log);
        }
        let t = check();
        match picks.iter().find(|(n, ..)| !t.have.iter().any(|h| h == n)) {
            Some((_, _, label)) => {
                // Show winget's reason, so the user (and a bug report) can see what went wrong.
                let why = notes
                    .iter()
                    .find(|(l, ..)| l == label)
                    .map(|(_, code, line)| match code {
                        Some(c) if WINGET_PRESENT.contains(c) => " winget says it is installed, but Mimi cannot find it. Restart Windows, then try again.".to_string(),
                        Some(c) if !line.is_empty() => format!(" winget: {line} (code {c})"),
                        Some(c) => format!(" winget code {c}."),
                        None => format!(" {line}."),
                    })
                    .unwrap_or_default();
                Err(format!("{label} did not install.{why}").chars().take(220).collect())
            }
            None => Ok(t),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use w62::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    fn assert_usable(got: &str, sys32: &str) {
        assert!(!got.contains('\0'), "NUL in the registry PATH: {got:?}");
        assert!(got.to_lowercase().contains(&sys32.to_lowercase()), "{got:?}");
        let ok = hidden(Command::new("cmd.exe").args(["/c", "exit", "0"]).env("PATH", got)).status();
        assert!(ok.is_ok_and(|s| s.success()), "cmd.exe did not start with PATH {got:?}");
    }

    #[test]
    fn conv_setup_payload_has_the_apps_key_order() {
        let (emit, seen) = crate::events::recorder();
        send(&emit, "conv-setup", &setup_event("Pandoc", 1, 2));
        assert_eq!(seen(), [r#"conv-setup {"n":1,"name":"Pandoc","total":2}"#]);
    }

    /// Read only: the machine's own PATH.
    #[test]
    fn the_machine_registry_path_has_no_nul_and_an_engine_can_start() {
        let got = reg_value(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment", "Path");
        assert_usable(&got, r"\System32");
    }

    /// A REG_EXPAND_SZ Path whose %VARS% expand to something shorter than they are written.
    #[test]
    #[ignore = "writes a temporary key under HKCU"]
    fn registry_path_has_no_nul_and_an_engine_can_start() {
        let key = format!(r"Software\MimiTest-{}", std::process::id());
        let sys32 = r"C:\Windows\System32";
        let data = format!("%PROCESSOR_ARCHITECTURE%;%PROCESSOR_ARCHITECTURE%;{sys32};");
        let add = Command::new("reg").args(["add", &format!(r"HKCU\{key}"), "/v", "Path", "/t", "REG_EXPAND_SZ", "/d", &data, "/f"]).output().unwrap();
        assert!(add.status.success());
        let got = reg_value(HKEY_CURRENT_USER, &key, "Path");
        let _ = Command::new("reg").args(["delete", &format!(r"HKCU\{key}"), "/f"]).output();
        assert_usable(&got, sys32);
    }
}
