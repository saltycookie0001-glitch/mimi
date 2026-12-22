//! File converter ("Gulp"): Mimi eats a file and gives it back in another format.
//! The work is done by Pandoc, LibreOffice, ImageMagick and FFmpeg; convert/route.rs picks the
//! engine and convert/run.rs runs it (a Rust port of the converting-files script by Oskar
//! Austegard, MIT, see src-tauri/converter/LICENSE). Mimi needs no Python.
//! The result is saved next to the original.

mod pics;
pub(crate) mod route;
pub(crate) mod run;

use crate::convert_setup::fresh_path;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// The last file Mimi made: only this path may be opened or shown from the page.
#[derive(Default)]
pub struct Converted(Mutex<Option<PathBuf>>);

/// Makes `name.ext` next to the input (`name (2).ext` and so on when that exists) as an empty file that
/// only this call owns: create_new cannot take over a file that appeared a moment ago.
pub(crate) fn reserve(input: &Path, target: &str) -> Result<PathBuf, String> {
    let dir = input.parent().unwrap_or(Path::new("."));
    let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
    for n in 1..1000 {
        let out = dir.join(if n == 1 { format!("{stem}.{target}") } else { format!("{stem} ({n}).{target}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&out) {
            Ok(_) => return Ok(out),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("Cannot save next to the original: {e}")),
        }
    }
    Err("Too many files with that name.".into())
}

/// Every target that convert.ts offers. Nothing else (for example exe or bat) is accepted.
const TARGETS: &[&str] = &[
    "pdf", "docx", "odt", "txt", "md", "html", "rtf", "epub", "csv", "xlsx", "ods", "pptx", "odp", "png", "jpg", "webp",
    "avif", "ico", "gif", "bmp", "tiff", "mp4", "mp3", "wav", "flac", "m4a", "ogg", "opus", "webm", "mkv", "mov",
];

/// Converts `input` to `target` (an extension). Returns the new file's path and size in bytes.
#[tauri::command]
pub async fn convert_file(input: String, target: String, done: State<'_, Converted>) -> Result<(String, u64), String> {
    let target = target.to_ascii_lowercase();
    if !TARGETS.contains(&target.as_str()) {
        return Err("Unknown file type.".into());
    }
    let input = PathBuf::from(&input);
    // Absolute only: a value like "--plan" must never reach an engine as an option.
    if !input.is_absolute() || !input.is_file() {
        return Err("That file is gone.".into());
    }
    // A fresh PATH: tools that Mimi installed a minute ago (convert_setup.rs) are found too.
    let path = fresh_path();
    // The engine can run for minutes: a worker thread, never the UI thread.
    let out = reserve(&input, &target)?;
    let worker = out.clone();
    match tauri::async_runtime::spawn_blocking(move || run::convert(&input, &worker, &path)).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(e), // run::convert removed OUT
        Err(e) => {
            let _ = std::fs::remove_file(&out); // the worker panicked
            return Err(e.to_string());
        }
    }
    let bytes = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
    *done.0.lock().unwrap() = Some(out.clone());
    Ok((out.to_string_lossy().into_owned(), bytes))
}

/// Shows the Windows file picker. Returns the chosen path, or None.
#[tauri::command]
pub async fn convert_browse(app: AppHandle) -> Option<String> {
    let pick = tauri::async_runtime::spawn_blocking(move || app.dialog().file().set_title(crate::lang::tr("Feed Mimi a file", "Дай Mimi файл", "Mimiyə fayl yedirin")).blocking_pick_file()).await.ok()??;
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
