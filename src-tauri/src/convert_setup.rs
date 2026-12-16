//! Finds the converter's tools (Python and the engines) and installs missing ones with winget.
//! winget ships with Windows 11; every package here is free and comes from its official source.

use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;
use tauri::{path::BaseDirectory, AppHandle, Emitter, Manager};

/// The only packages Mimi installs. The page names a tool; it can never pass a package id.
const PKG: &[(&str, &str, &str)] = &[
    ("python", "Python.Python.3.13", "Python"),
    ("pandoc", "JohnMacFarlane.Pandoc", "Pandoc"),
    ("libreoffice", "TheDocumentFoundation.LibreOffice", "LibreOffice"),
    ("imagemagick", "ImageMagick.ImageMagick", "ImageMagick"),
    ("ffmpeg", "Gyan.FFmpeg", "FFmpeg"),
];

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
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(";")
}

#[cfg(windows)]
fn reg_path(root: w62::Win32::System::Registry::HKEY, key: &str) -> String {
    use w62::core::HSTRING;
    use w62::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};
    let (key, name) = (HSTRING::from(key), HSTRING::from("Path"));
    let mut buf = vec![0u16; 32768];
    let mut bytes = (buf.len() * 2) as u32;
    // RRF_RT_REG_SZ also returns REG_EXPAND_SZ values, with %VARS% expanded.
    let r = unsafe { RegGetValueW(root, &key, &name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut bytes)) };
    if r.is_err() {
        return String::new();
    }
    let n = (bytes as usize / 2).saturating_sub(1).min(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

/// A Python 3 that runs. First the embeddable Python that ships with Mimi (src-tauri/python,
/// scripts/fetch-python.ts), so users need no Python install; then PATH (not the Microsoft Store
/// alias) and the folders Python's installer uses.
pub fn python(app: &AppHandle, path: &str) -> Option<PathBuf> {
    let bundled = app.path().resolve("python/python.exe", BaseDirectory::Resource).ok();
    let source = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("python").join("python.exe"));
    let mut cands: Vec<PathBuf> = [bundled, source].into_iter().flatten().filter(|p| p.is_file()).collect();
    cands.extend(["python".into(), "py".into()]);
    for base in [std::env::var("LOCALAPPDATA").map(|l| format!(r"{l}\Programs\Python")), std::env::var("ProgramFiles")] {
        let Ok(base) = base else { continue };
        // "Python313" -> 313: the newest first (a text sort would put Python39 before Python313).
        let ver = |d: &PathBuf| d.file_name().and_then(|n| n.to_string_lossy().strip_prefix("Python3").and_then(|v| v.parse::<u32>().ok()));
        let mut dirs: Vec<_> = std::fs::read_dir(&base).into_iter().flatten().flatten().map(|e| e.path()).filter(|d| ver(d).is_some()).collect();
        dirs.sort_by_key(|d| std::cmp::Reverse(ver(d)));
        cands.extend(dirs.into_iter().map(|d| d.join("python.exe")));
    }
    cands.into_iter().find(|p| {
        let o = hidden(Command::new(p).env("PATH", path).args(["-c", "import sys; print(sys.version_info[0])"])).output();
        o.is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "3")
    })
}

fn has_winget() -> bool {
    hidden(Command::new("winget").arg("--version")).output().is_ok_and(|o| o.status.success())
}

fn check(app: &AppHandle) -> Tools {
    let path = fresh_path();
    let mut have = vec![];
    let Some(py) = python(app, &path) else { return Tools { have, winget: has_winget() } };
    have.push("python".to_string());
    if let Ok(script) = crate::convert::script(app) {
        let out = hidden(Command::new(py).env("PATH", &path).args(["-X", "utf8"]).arg(script).arg("--check")).output();
        for line in out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default().lines() {
            let mut it = line.split_whitespace();
            // "--check" prints "name  C:\path\to.exe" or "name  NOT INSTALLED".
            if let (Some(name), Some(rest)) = (it.next(), it.next())
                && rest != "NOT"
                && PKG.iter().any(|(n, ..)| *n == name)
            {
                have.push(name.to_string());
            }
        }
    }
    Tools { have, winget: has_winget() }
}

/// Which converter tools this PC has.
#[tauri::command]
pub async fn convert_tools(app: AppHandle) -> Tools {
    tauri::async_runtime::spawn_blocking(move || check(&app)).await.unwrap_or_default()
}

/// Installs the named tools one by one. Emits "conv-setup" { name, n, total } before each.
/// LibreOffice installs for all users, so Windows may ask for permission (UAC).
#[tauri::command]
pub async fn convert_install(app: AppHandle, tools: Vec<String>) -> Result<Tools, String> {
    let picks: Vec<_> = PKG.iter().filter(|(n, ..)| tools.iter().any(|t| t == n)).copied().collect();
    if picks.is_empty() || picks.len() != tools.len() {
        return Err("Unknown tool.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        if !has_winget() {
            return Err("winget is missing: install \"App Installer\" from the Microsoft Store.".to_string());
        }
        let total = picks.len();
        let mut notes: Vec<(String, Option<i32>, String)> = vec![];
        for (i, (_, id, label)) in picks.iter().enumerate() {
            let _ = app.emit("conv-setup", serde_json::json!({ "name": label, "n": i + 1, "total": total }));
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
                let line = text.lines().flat_map(|l| l.split('\r')).map(str::trim)
                    .rfind(|l| l.chars().any(|c| c.is_alphabetic()) && !l.contains('█') && !l.contains('▒'))
                    .unwrap_or("").to_string();
                notes.push((label.to_string(), code, line));
            } else {
                notes.push((label.to_string(), None, "winget did not start".into()));
            }
            let _ = std::fs::remove_file(&log);
        }
        let t = check(&app);
        match picks.iter().find(|(n, ..)| !t.have.iter().any(|h| h == n)) {
            Some((_, _, label)) => {
                // Show winget's reason, so the user (and a bug report) can see what went wrong.
                let why = notes.iter().find(|(l, ..)| l == label).map(|(_, code, line)| match code {
                    Some(c) if !line.is_empty() => format!(" winget: {line} (code {c})"),
                    Some(c) => format!(" winget code {c}."),
                    None => format!(" {line}."),
                }).unwrap_or_default();
                Err(format!("{label} did not install.{why}").chars().take(220).collect())
            }
            None => Ok(t),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
