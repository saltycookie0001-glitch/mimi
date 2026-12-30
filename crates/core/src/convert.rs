//! File converter ("Gulp"): Mimi eats a file and gives it back in another format.
//! The work is done by Pandoc, LibreOffice, ImageMagick and FFmpeg; convert/route.rs picks the
//! engine and convert/run.rs runs it (a Rust port of the converting-files script by Oskar
//! Austegard, MIT, see src-tauri/converter/LICENSE). Mimi needs no Python.
//! The result is saved next to the original.

pub mod pics;
pub mod route;
pub mod run;

use crate::convert_setup::fresh_path;
use crate::host::{Open, Opener};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// The last file Mimi made: only this path may be opened or shown from the page.
static DONE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Makes `name.ext` next to the input (`name (2).ext` and so on when that exists) as an empty file that
/// only this call owns: create_new cannot take over a file that appeared a moment ago.
pub(crate) fn reserve(input: &Path, target: &str) -> Result<PathBuf, String> {
    let dir = input.parent().unwrap_or(Path::new("."));
    let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
    // Room for " (999)" and the new extension under the 255 units that a file name may have.
    let mut units = 0;
    let stem: String = stem.chars().take_while(|c| (units += c.len_utf16(), units <= 230).1).collect();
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
    "pdf", "docx", "odt", "txt", "md", "html", "rtf", "epub", "csv", "xlsx", "ods", "pptx", "odp", "png", "jpg", "webp", "avif", "ico", "gif", "bmp", "tiff", "mp4", "mp3", "wav", "flac", "m4a",
    "ogg", "opus", "webm", "mkv", "mov",
];

/// Converts `input` to `target` (an extension). Returns the new file's path and size in bytes.
pub async fn convert_file(input: String, target: String) -> Result<(String, u64), String> {
    convert_file_job(input, target, Arc::default()).await
}

/// `convert_file` that stops when `cancel` becomes true: the engine and its children are ended, and nothing is left
/// next to the original. Pictures that Mimi converts herself cannot be stopped midway: their result is thrown away.
pub async fn convert_file_job(input: String, target: String, cancel: Arc<AtomicBool>) -> Result<(String, u64), String> {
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
    let out = crate::async_runtime::spawn_blocking(move || run::convert_new(&input, &target, &path, &cancel)).await.map_err(|e| e.to_string())??;
    let bytes = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
    *DONE.lock().unwrap_or_else(|e| e.into_inner()) = Some(out.clone());
    Ok((out.to_string_lossy().into_owned(), bytes))
}

/// Shows the Windows file picker: `pick` is the host's dialog with this title. It blocks: call it on a worker thread.
pub fn convert_browse(pick: impl FnOnce(&str) -> Option<PathBuf>) -> Option<String> {
    pick(crate::lang::tr("Feed Mimi a file", "Дай Mimi файл", "Mimiyə fayl yedirin")).map(|p| p.to_string_lossy().into_owned())
}

/// Opens the last converted file (`folder`: shows it in Explorer instead).
pub fn convert_open(open: &Opener, folder: bool) -> Result<(), String> {
    let path = DONE.lock().unwrap().clone().ok_or("No converted file yet.")?;
    if !path.is_file() {
        return Err("That file is gone.".into());
    }
    open(if folder { Open::Reveal(path) } else { Open::Path(path) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_converted_file_opens() {
        let (open, asked) = crate::host::recorder();
        assert_eq!(convert_open(&open, false), Err("No converted file yet.".into()));
        let file = std::env::temp_dir().join(format!("mimi-converted-{}.txt", std::process::id()));
        *DONE.lock().unwrap() = Some(file.clone());
        assert_eq!(convert_open(&open, false), Err("That file is gone.".into()));
        assert!(asked().is_empty());
        std::fs::write(&file, "x").unwrap();
        convert_open(&open, false).unwrap();
        convert_open(&open, true).unwrap();
        assert_eq!(asked(), [Open::Path(file.clone()), Open::Reveal(file.clone())]);
        // The title follows the language, which other tests change.
        assert_eq!(convert_browse(|title| (!title.is_empty()).then(|| PathBuf::from("x"))).as_deref(), Some("x"));
        let _ = std::fs::remove_file(file);
    }
}
