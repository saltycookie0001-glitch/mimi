//! Screenshot shelf: Win+Shift+S snips (and Snipping Tool autosaves) land on a shelf in Mimi.
//! Copies live in %APPDATA%\com.mimi.island\shelf\ (index.json + files + thumbnails); Mimi never
//! touches the owner's originals. clip.rs watches, dragout.rs drags files out, ocr.rs reads text.

pub mod beam;
pub mod clip;
mod dragout;
pub mod notes;
pub mod ocr;

use crate::convert::{self, run};
use crate::convert_setup::fresh_path;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;

const MAX_SHOTS: usize = 20;
const MAX_BYTES: u64 = 200 * 1024 * 1024;
/// Shots and files expire after 14 days; pinned ones never do.
// ponytail: fixed 14 days. Upgrade: a Settings choice.
const MAX_AGE_MS: i64 = 14 * 24 * 3600 * 1000;

/// The watchers do nothing while this is false (the page speaks at start and on the Settings switch).
pub(super) static WATCH: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    /// "shot" | "file" | "note" (shelf/notes.rs; notes never expire).
    pub kind: String,
    pub name: String,
    /// File name inside the shelf folder ("" for a note).
    pub file: String,
    pub w: u32,
    pub h: u32,
    pub bytes: u64,
    /// Unix milliseconds.
    pub at: i64,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub pinned: bool,
}

#[derive(Serialize)]
pub struct ItemView {
    #[serde(flatten)]
    item: Item,
    /// data:image/jpeg;base64,... or "".
    thumb: String,
}

#[derive(Default)]
pub struct Shelf(Mutex<Vec<Item>>);

#[derive(Serialize, Deserialize)]
struct Index {
    v: u32,
    items: Vec<Item>,
}

fn items(app: &AppHandle) -> std::sync::MutexGuard<'_, Vec<Item>> {
    app.state::<Shelf>().inner().0.lock().unwrap_or_else(|e| e.into_inner())
}

/// Screenshots are bulky and rebuildable, so they live in the local (not roaming) app folder.
pub(super) fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    let d = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("shelf");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
}

/// One-off move of an old Roaming shelf (up to 0.2.7 test builds) into the local folder. Files first, the index last,
/// so a crash in the middle is finished on the next start. Does nothing when the new shelf already has an index.
fn migrate(old: &Path, new: &Path) -> bool {
    if !old.is_dir() || old == new || new.join("index.json").exists() || std::fs::create_dir_all(new).is_err() {
        return false;
    }
    let Ok(rd) = std::fs::read_dir(old) else { return false };
    let mut names: Vec<_> = rd.flatten().map(|e| e.file_name()).collect();
    names.sort_by_key(|n| n.to_string_lossy().starts_with("index.json"));
    for n in names {
        let (from, to) = (old.join(&n), new.join(&n));
        if to.exists() {
            continue;
        }
        if std::fs::rename(&from, &to).is_err() && std::fs::copy(&from, &to).is_ok() {
            let _ = std::fs::remove_file(&from);
        }
    }
    let _ = std::fs::remove_dir(old); // only removes an empty folder
    true
}

/// A name the shelf made itself: no folder parts. The page never sends names, only ids.
fn safe_name(n: &str) -> bool {
    !n.is_empty() && !n.contains(['/', '\\', ':']) && n != "." && n != ".."
}

/// Ids are made by new_id(): digits, lower-case hex and hyphens.
fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'-')
}

fn load_index(dir: &Path) -> Vec<Item> {
    let p = dir.join("index.json");
    let Ok(text) = std::fs::read_to_string(&p) else { return Vec::new() };
    match serde_json::from_str::<Index>(&text) {
        Ok(i) => i.items.into_iter().filter(|i| safe_id(&i.id) && (i.file.is_empty() || safe_name(&i.file))).collect(),
        Err(e) => {
            // Keep a damaged file for repair; never write an empty list over it.
            eprintln!("mimi: shelf index is damaged ({e}); kept as index.json.bak");
            let _ = std::fs::rename(&p, dir.join("index.json.bak"));
            Vec::new()
        }
    }
}

fn save_index(dir: &Path, items: &[Item]) {
    let Ok(json) = serde_json::to_string(&Index { v: 1, items: items.to_vec() }) else { return };
    let tmp = dir.join("index.json.tmp");
    if std::fs::write(&tmp, json).is_ok() {
        let _ = std::fs::rename(&tmp, dir.join("index.json"));
    }
}

/// Removes expired and surplus items (never pinned ones, never notes). Returns what to delete from disk.
fn trim(items: &mut Vec<Item>, now: i64) -> Vec<Item> {
    let mut gone = Vec::new();
    let droppable = |i: &Item| !i.pinned && i.kind != "note";
    let mut keep = Vec::new();
    for i in items.drain(..) {
        if droppable(&i) && now - i.at > MAX_AGE_MS { gone.push(i) } else { keep.push(i) }
    }
    // Newest first: drop from the end while there are too many or too many bytes.
    let (mut count, mut bytes) = (0usize, 0u64);
    let mut out = Vec::new();
    for i in keep {
        if droppable(&i) {
            count += 1;
            bytes += i.bytes;
            if count > MAX_SHOTS || bytes > MAX_BYTES {
                gone.push(i);
                continue;
            }
        }
        out.push(i);
    }
    *items = out;
    gone
}

fn remove_files(dir: &Path, i: &Item) {
    if safe_name(&i.file) {
        let _ = std::fs::remove_file(dir.join(&i.file));
    }
    let _ = std::fs::remove_file(dir.join(format!("{}.t.jpg", i.id)));
}

fn new_id() -> String {
    let mut r = [0u8; 2];
    let _ = getrandom::fill(&mut r);
    format!("{}-{:02x}{:02x}", Local::now().format("%Y%m%d-%H%M%S"), r[0], r[1])
}

/// Saves the list, deletes what trim removed, and tells the page.
fn commit(app: &AppHandle, list: &mut Vec<Item>) {
    let Ok(d) = dir(app) else { return };
    for g in trim(list, Local::now().timestamp_millis()) {
        remove_files(&d, &g);
    }
    save_index(&d, list);
    let _ = app.emit("shelf", ());
}

/// JPEG thumbnail, 176x112 at most.
fn thumb_jpeg(img: &image::DynamicImage) -> Option<Vec<u8>> {
    let t = img.thumbnail(176, 112).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).encode_image(&t).ok()?;
    Some(out)
}

/// Adds a picture (PNG or JPEG bytes) to the shelf as a copy. Returns (w, h).
pub(super) fn add_image(app: &AppHandle, bytes: &[u8], ext: &str) -> Result<(u32, u32), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let (w, h) = (img.width(), img.height());
    let d = dir(app)?;
    let id = new_id();
    let stem = format!("Mimi shot {}", Local::now().format("%Y-%m-%d %H-%M-%S"));
    // create_new: two snips in the same second can never take the same file.
    let mut n = 1;
    let file = loop {
        let name = if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") };
        match std::fs::OpenOptions::new().write(true).create_new(true).open(d.join(&name)) {
            Ok(mut f) => {
                std::io::Write::write_all(&mut f, bytes).map_err(|e| e.to_string())?;
                break name;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
            Err(e) => return Err(e.to_string()),
        }
    };
    if let Some(t) = thumb_jpeg(&img) {
        let _ = std::fs::write(d.join(format!("{id}.t.jpg")), t);
    }
    let item = Item { id: id.clone(), kind: "shot".into(), name: file.clone(), file, w, h, bytes: bytes.len() as u64, at: Local::now().timestamp_millis(), text: String::new(), pinned: false };
    let mut list = items(app);
    list.insert(0, item);
    commit(app, &mut list);
    drop(list);
    let _ = app.emit("shelf-new", id);
    Ok((w, h))
}

/// Removes what a crash can leave behind: empty files (a reserved convert target) and thumbnails of gone items.
fn sweep(dir: &Path, list: &[Item]) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let orphan_thumb = name.strip_suffix(".t.jpg").is_some_and(|id| !list.iter().any(|i| i.id == id));
        let empty = e.metadata().is_ok_and(|m| m.is_file() && m.len() == 0) && !name.starts_with("index.json");
        let part = name.starts_with(".beam-") && name.ends_with(".part"); // an unfinished phone upload
        if orphan_thumb || empty || part {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

pub fn spawn(app: AppHandle) {
    if let (Ok(old), Ok(new)) = (app.path().app_config_dir().map(|p| p.join("shelf")), app.path().app_local_data_dir().map(|p| p.join("shelf"))) {
        migrate(&old, &new);
    }
    if let Ok(d) = dir(&app) {
        let mut list = load_index(&d);
        // Drop items whose file is gone, then expired ones.
        list.retain(|i| i.file.is_empty() || d.join(&i.file).is_file());
        sweep(&d, &list);
        *items(&app) = list;
        commit(&app, &mut items(&app));
    }
    clip::spawn(app);
}

fn find(app: &AppHandle, id: &str) -> Result<Item, String> {
    items(app).iter().find(|i| i.id == id).cloned().ok_or_else(|| "That item is gone.".to_string())
}

fn thumb_of(d: &Path, i: &Item) -> String {
    match std::fs::read(d.join(format!("{}.t.jpg", i.id))) {
        Ok(b) => format!("data:image/jpeg;base64,{}", crate::media::base64(&b)),
        Err(_) => String::new(),
    }
}

#[tauri::command(async)]
pub fn shelf_list(app: AppHandle) -> Vec<ItemView> {
    let Ok(d) = dir(&app) else { return Vec::new() };
    {
        // The app can run for weeks: expire old shots here too.
        let mut list = items(&app);
        let now = Local::now().timestamp_millis();
        if list.iter().any(|i| !i.pinned && i.kind != "note" && now - i.at > MAX_AGE_MS) {
            commit(&app, &mut list);
        }
    }
    let mut list = items(&app).clone();
    list.retain(|i| i.file.is_empty() || d.join(&i.file).is_file());
    list.into_iter().map(|i| ItemView { thumb: thumb_of(&d, &i), item: i }).collect()
}

#[tauri::command(async)]
pub fn shelf_delete(app: AppHandle, id: String) -> Result<(), String> {
    let d = dir(&app)?;
    let mut list = items(&app);
    let pos = list.iter().position(|i| i.id == id).ok_or("That item is gone.")?;
    let gone = list.remove(pos);
    remove_files(&d, &gone);
    save_index(&d, &list);
    let _ = app.emit("shelf", ());
    Ok(())
}

#[tauri::command(async)]
pub fn shelf_pin(app: AppHandle, id: String, on: bool) -> Result<(), String> {
    let d = dir(&app)?;
    let mut list = items(&app);
    list.iter_mut().find(|i| i.id == id).ok_or("That item is gone.")?.pinned = on;
    save_index(&d, &list);
    let _ = app.emit("shelf", ());
    Ok(())
}

#[tauri::command]
pub fn shelf_enable(on: bool) {
    WATCH.store(on, Ordering::Relaxed);
}

/// The picture file of a shot or file item (png or jpg only).
pub(super) fn picture(app: &AppHandle, id: &str) -> Result<(Item, PathBuf), String> {
    let it = find(app, id)?;
    let ext = Path::new(&it.file).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if it.kind == "note" || !["png", "jpg", "jpeg"].contains(&ext.as_str()) || !safe_name(&it.file) {
        return Err("Not a picture.".into());
    }
    let p = dir(app)?.join(&it.file);
    Ok((it, p))
}

/// JPG or PDF copy of a picture. The result becomes a new shelf item.
#[tauri::command]
pub async fn shelf_convert(app: AppHandle, id: String, target: String) -> Result<(), String> {
    if target != "jpg" && target != "pdf" {
        return Err("Unknown file type.".into());
    }
    let (src, input) = picture(&app, &id)?;
    let out = convert::reserve(&input, &target)?;
    let (worker, path) = (out.clone(), fresh_path());
    match tauri::async_runtime::spawn_blocking(move || run::convert(&input, &worker, &path)).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(e),
        Err(e) => {
            let _ = std::fs::remove_file(&out);
            return Err(e.to_string());
        }
    }
    let d = dir(&app)?;
    let new_id = new_id();
    let _ = std::fs::copy(d.join(format!("{}.t.jpg", src.id)), d.join(format!("{new_id}.t.jpg")));
    let file = out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let bytes = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
    let item = Item { id: new_id, kind: "file".into(), name: file.clone(), file, w: src.w, h: src.h, bytes, at: Local::now().timestamp_millis(), text: String::new(), pinned: false };
    let mut list = items(&app);
    list.insert(0, item);
    commit(&app, &mut list);
    Ok(())
}

#[tauri::command(async)]
pub fn shelf_open(app: AppHandle, id: String) -> Result<(), String> {
    let it = find(&app, &id)?;
    let ext = Path::new(&it.file).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if !safe_name(&it.file) || !["png", "jpg", "jpeg", "pdf"].contains(&ext.as_str()) {
        return Err("Nothing to open.".into());
    }
    let p = dir(&app)?.join(&it.file);
    app.opener().open_path(p.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn shelf_drag(app: AppHandle, id: String) -> Result<(), String> {
    let it = find(&app, &id)?;
    if !safe_name(&it.file) {
        return Err("Nothing to drag.".into());
    }
    dragout::start(&app, dir(&app)?.join(&it.file)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn it(id: &str, at: i64, bytes: u64, pinned: bool, kind: &str) -> Item {
        Item { id: id.into(), kind: kind.into(), name: id.into(), file: format!("{id}.png"), w: 1, h: 1, bytes, at, text: String::new(), pinned }
    }

    #[test]
    fn index_round_trip_and_bad_file_kept() {
        let d = std::env::temp_dir().join(format!("mimi-shelf-test-{}", new_id()));
        std::fs::create_dir_all(&d).unwrap();
        let list = vec![it("a", 5, 10, true, "shot")];
        save_index(&d, &list);
        assert_eq!(load_index(&d), list);
        std::fs::write(d.join("index.json"), "{ not json").unwrap();
        assert!(load_index(&d).is_empty());
        assert!(d.join("index.json.bak").is_file());
        assert!(!d.join("index.json").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn trim_keeps_newest_20_and_pinned() {
        let now = 1_000_000_000_000;
        let mut v: Vec<Item> = (0..25).map(|n| it(&format!("s{n}"), now - n, 1, false, "shot")).collect();
        v.push(it("old-pin", now - MAX_AGE_MS - 5, 1, true, "shot"));
        v.push(it("old", now - MAX_AGE_MS - 5, 1, false, "shot"));
        v.push(it("note", now - MAX_AGE_MS * 3, 0, false, "note"));
        let gone = trim(&mut v, now);
        assert_eq!(v.iter().filter(|i| !i.pinned && i.kind == "shot").count(), 20);
        assert_eq!(v[0].id, "s0");
        assert!(v.iter().any(|i| i.id == "old-pin") && v.iter().any(|i| i.id == "note"));
        assert!(gone.iter().any(|i| i.id == "old") && gone.len() == 6);
    }

    #[test]
    fn trim_by_bytes() {
        let now = 5_000_000_000_000;
        let mut v = vec![it("a", now, MAX_BYTES - 1, false, "shot"), it("b", now - 1, 10, false, "shot")];
        assert_eq!(trim(&mut v, now).len(), 1);
        assert_eq!(v[0].id, "a");
    }

    #[test]
    fn old_shelf_moves_once_with_pins_and_notes() {
        let root = std::env::temp_dir().join(format!("mimi-shelf-mig-{}", new_id()));
        let (old, new) = (root.join("roaming"), root.join("local"));
        std::fs::create_dir_all(&old).unwrap();
        let mut pinned = it("a", 5, 10, true, "shot");
        pinned.pinned = true;
        let list = vec![pinned, it("n", 6, 0, false, "note")];
        save_index(&old, &list);
        std::fs::write(old.join("a.png"), b"png").unwrap();
        std::fs::write(old.join("a.t.jpg"), b"jpg").unwrap();
        assert!(migrate(&old, &new));
        assert_eq!(load_index(&new), list, "pins and notes kept");
        assert!(new.join("a.png").is_file() && new.join("a.t.jpg").is_file());
        assert!(!old.exists(), "empty old folder removed");
        assert!(!migrate(&old, &new), "second run does nothing");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn names_and_ids() {
        assert!(safe_name("Mimi shot 2026-12-16 10-00-00.png"));
        for bad in ["", "..", "a/b.png", "..\\x", "C:x"] {
            assert!(!safe_name(bad), "{bad}");
        }
        let id = new_id();
        assert!(safe_id(&id) && !safe_id("..\\x") && !safe_id("") && !safe_id("a/b"));
        assert_eq!(id.len(), "20261216-100000-abcd".len());
        assert!(id.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
    }
}
