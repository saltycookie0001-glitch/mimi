//! File converter ("Gulp"): Mimi eats a file and gives it back in another format.
//! The work is done by the converting-files skill's script (Pandoc, LibreOffice,
//! ImageMagick, FFmpeg). The result is saved next to the original.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use tauri::{path::BaseDirectory, AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// The last file Mimi made: only this path may be opened or shown from the page.
#[derive(Default)]
pub struct Converted(Mutex<Option<PathBuf>>);

// ponytail: Mimi needs Python and the skill at ~/.dsh/skills/converting-files.
// Upgrade: port the routing to Rust and bundle the script with the installer.
/// The converter script that ships with Mimi (src-tauri/converter/convert.py, MIT, see converter/LICENSE).
/// Order: the copy bundled with the installed app, the source tree (dev runs), the owner's skill folder.
fn script(app: &AppHandle) -> Result<PathBuf, String> {
    let bundled = app.path().resolve("converter/convert.py", BaseDirectory::Resource).ok();
    let source = Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("converter").join("convert.py"));
    let skill = std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(r".dsh\skills\converting-files\scripts\convert.py"));
    [bundled, source, skill].into_iter().flatten().find(|p| p.is_file()).ok_or_else(|| "The converter script is missing.".into())
}

/// `name.ext` next to the input; `name (2).ext` and so on when that exists.
fn free_path(input: &Path, target: &str) -> PathBuf {
    let dir = input.parent().unwrap_or(Path::new("."));
    let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
    let mut out = dir.join(format!("{stem}.{target}"));
    let mut n = 2;
    while out.exists() {
        out = dir.join(format!("{stem} ({n}).{target}"));
        n += 1;
    }
    out
}

fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flash
    }
    cmd
}

/// Every target that convert.ts offers. Nothing else (for example exe or bat) is accepted.
const TARGETS: &[&str] = &[
    "pdf", "docx", "odt", "txt", "md", "html", "rtf", "epub", "csv", "xlsx", "ods", "pptx", "odp", "png", "jpg", "webp",
    "avif", "ico", "gif", "bmp", "tiff", "mp4", "mp3", "wav", "flac", "m4a", "ogg", "opus", "webm", "mkv", "mov",
];

fn run(script: PathBuf, input: PathBuf, target: String) -> Result<PathBuf, String> {
    let out = free_path(&input, &target);
    let mut last = String::from("Python was not found.");
    for py in ["python", "py"] {
        let res = hidden(Command::new(py).arg("-X").arg("utf8").arg(&script).arg(&input).arg(&out)).output();
        let Ok(o) = res else { continue };
        if o.status.success() && out.is_file() {
            return Ok(out);
        }
        // 9009: the Microsoft Store "python" alias, which only says "Python was not found".
        if o.status.code() == Some(9009) {
            continue;
        }
        let err = String::from_utf8_lossy(&o.stderr);
        last = err.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("The conversion failed.").to_string();
        break; // Python ran: its error is the answer, do not try the next launcher
    }
    Err(last.chars().take(160).collect())
}

/// Converts `input` to `target` (an extension). Returns the new file's path and size in bytes.
#[tauri::command]
pub async fn convert_file(app: AppHandle, input: String, target: String, done: State<'_, Converted>) -> Result<(String, u64), String> {
    let target = target.to_ascii_lowercase();
    if !TARGETS.contains(&target.as_str()) {
        return Err("Unknown file type.".into());
    }
    let input = PathBuf::from(&input);
    // Absolute only: a value like "--plan" must never reach convert.py as an option.
    if !input.is_absolute() || !input.is_file() {
        return Err("That file is gone.".into());
    }
    let script = script(&app)?;
    let out = tauri::async_runtime::spawn_blocking(move || run(script, input, target)).await.map_err(|e| e.to_string())??;
    let bytes = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
    *done.0.lock().unwrap() = Some(out.clone());
    Ok((out.to_string_lossy().into_owned(), bytes))
}

/// Shows the Windows file picker. Returns the chosen path, or None.
#[tauri::command]
pub async fn convert_browse(app: AppHandle) -> Option<String> {
    let pick = tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_title("Feed Mimi a file").blocking_pick_file()).await.ok()??;
    pick.into_path().ok().map(|p| p.to_string_lossy().into_owned())
}

/// Opens the last converted file (`folder`: shows it in Explorer instead).
#[tauri::command]
pub fn convert_open(app: AppHandle, folder: bool) -> Result<(), String> {
    let path = app.state::<Converted>().0.lock().unwrap().clone().ok_or("No converted file yet.")?;
    if !path.is_file() {
        return Err("That file is gone.".into());
    }
    if folder {
        app.opener().reveal_item_in_dir(&path).map_err(|e| e.to_string())
    } else {
        app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
    }
}
