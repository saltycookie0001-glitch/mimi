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
use crate::datafile::{self, Fail};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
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

/// Why index.json may not be written, and nothing may be swept yet.
#[derive(Default)]
struct Wait {
    /// index.json could not be loaded and is still in place.
    unread: bool,
    /// The old Roaming shelf folder, while its index has not moved.
    old: Option<PathBuf>,
    /// The last write failed: the list on disk is old.
    unsaved: bool,
}

impl Wait {
    fn on(&self) -> bool {
        self.unread || self.old.is_some()
    }
}

static WAIT: Mutex<Wait> = Mutex::new(Wait { unread: false, old: None, unsaved: false });

/// Lock order: items() first, then wait().
fn wait() -> MutexGuard<'static, Wait> {
    WAIT.lock().unwrap_or_else(|e| e.into_inner())
}

/// One-off move of an old Roaming shelf (up to 0.2.7 test builds) into the local folder. Files first, the index last,
/// so a crash in the middle is finished later. Does nothing when the new shelf already has an index. false: not done; the index
/// stays in the old folder while a file that it lists could not be moved (anything else may stay behind).
fn migrate(old: &Path, new: &Path) -> bool {
    if !old.is_dir() || old == new || new.join("index.json").exists() || std::fs::create_dir_all(new).is_err() {
        return false;
    }
    let Ok(rd) = std::fs::read_dir(old) else { return false };
    let mut names: Vec<_> = rd.flatten().map(|e| e.file_name()).collect();
    names.sort_by_key(|n| n.to_string_lossy().starts_with("index.json"));
    // None (the old list cannot be read): every file counts.
    let listed: Option<Vec<String>> = std::fs::read_to_string(old.join("index.json")).ok().and_then(|t| serde_json::from_str::<Index>(&t).ok()).map(|i| i.items.into_iter().map(|i| i.file).collect());
    let mut failed = false;
    for n in names {
        if failed && n.to_string_lossy().starts_with("index.json") {
            return false;
        }
        let (from, to) = (old.join(&n), new.join(&n));
        if to.exists() || std::fs::rename(&from, &to).is_ok() {
            continue;
        }
        if std::fs::copy(&from, &to).is_ok() {
            let _ = std::fs::remove_file(&from);
        } else {
            let _ = std::fs::remove_file(&to); // a half copy would pass for the file next time
            failed |= from.exists() && listed.as_ref().is_none_or(|l| l.iter().any(|f| n == f.as_str()));
        }
    }
    let _ = std::fs::remove_dir(old); // only removes an empty folder
    !failed
}

/// The old index is still the only one.
fn stuck(old: &Path, new: &Path) -> bool {
    old != new && !new.join("index.json").exists() && old.join("index.json").exists()
}

/// A name the shelf made itself: no folder parts. The page never sends names, only ids.
fn safe_name(n: &str) -> bool {
    !n.is_empty() && !n.contains(['/', '\\', ':']) && n != "." && n != ".."
}

/// Ids are made by new_id(): digits, lower-case hex and hyphens.
fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'-')
}

fn usable(list: Vec<Item>) -> Vec<Item> {
    list.into_iter().filter(|i| safe_id(&i.id) && (i.file.is_empty() || safe_name(&i.file))).collect()
}

/// Drop items whose file is gone.
fn present(dir: &Path, list: &mut Vec<Item>) {
    list.retain(|i| i.file.is_empty() || dir.join(&i.file).is_file());
}

/// The read at start. None: the list is unknown (held or damaged), not empty: nothing may be swept, and a held one is not written.
fn load_index(dir: &Path, w: &mut Wait) -> Option<Vec<Item>> {
    let p = dir.join("index.json");
    match datafile::read_at_start::<Index>(&p) {
        Ok(found) => Some(usable(found.map(|i| i.items).unwrap_or_default())),
        Err(Fail::Held(e)) => {
            eprintln!("mimi: shelf index cannot be read ({e}); nothing is written or deleted until it can");
            w.unread = true;
            None
        }
        // Keep a damaged file for repair; never write an empty list over it.
        Err(Fail::Damaged(e)) => {
            eprintln!("mimi: shelf index is damaged ({e}); kept as index.json.bak");
            w.unread = !datafile::keep(&p);
            None
        }
    }
}

/// The start of the shelf in `dir`; an old Roaming shelf `old` moves there first. None: see load_index.
fn open(old: Option<&Path>, dir: &Path, w: &mut Wait) -> Option<Vec<Item>> {
    if let Some(old) = old {
        migrate(old, dir);
        if stuck(old, dir) {
            w.old = Some(old.to_path_buf());
            return None;
        }
    }
    let mut list = load_index(dir, w)?;
    present(dir, &mut list);
    sweep(dir, &list);
    Some(list)
}

/// Reads again an index that could not be loaded; its items join the ones added since (newest first).
/// false: it is still in place, so nothing may be written over it.
fn settle(dir: &Path, list: &mut Vec<Item>, w: &mut Wait) -> bool {
    if let Some(old) = &w.old {
        migrate(old, dir);
        if stuck(old, dir) {
            return false;
        }
        w.old = None;
        w.unread = true; // the moved index is read below
    }
    if !w.unread {
        return true;
    }
    let p = dir.join("index.json");
    match datafile::read::<Index>(&p) {
        Ok(Some(i)) => {
            let mut old = usable(i.items);
            present(dir, &mut old);
            old.retain(|o| !list.iter().any(|n| n.id == o.id));
            list.extend(old);
        }
        Ok(None) => {}
        Err(Fail::Held(_)) => return false,
        Err(Fail::Damaged(_)) => {
            if !datafile::keep(&p) {
                return false;
            }
        }
    }
    w.unread = false;
    true
}

/// false: the list is not on disk.
fn save_index(dir: &Path, items: &[Item]) -> bool {
    let Ok(json) = serde_json::to_string(&Index { v: 1, items: items.to_vec() }) else { return false };
    let tmp = dir.join("index.json.tmp");
    crate::datafile::write_synced(&tmp, json.as_bytes()).is_ok() && std::fs::rename(&tmp, dir.join("index.json")).is_ok()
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
    commit_to(&d, list, &mut wait());
    let _ = app.emit("shelf", ()); // a change shows even while it cannot be written yet
}

fn commit_to(dir: &Path, list: &mut Vec<Item>, w: &mut Wait) {
    if !settle(dir, list, w) {
        return;
    }
    for g in trim(list, Local::now().timestamp_millis()) {
        remove_files(dir, &g);
    }
    w.unsaved = !save_index(dir, list);
}

/// The user's delete is final: the files go at once, also while the index is held.
fn delete_in(dir: &Path, list: &mut Vec<Item>, w: &mut Wait, id: &str) -> Result<(), String> {
    let pos = list.iter().position(|i| i.id == id).ok_or("That item is gone.")?;
    let gone = list.remove(pos);
    remove_files(dir, &gone);
    if settle(dir, list, w) {
        list.retain(|i| i.id != gone.id); // a late read brought the file's copy back
        w.unsaved = !save_index(dir, list);
    }
    Ok(())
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
    // A damaged index was moved to .bak: the thumbnails that existed then belong to its items.
    let kept = std::fs::metadata(dir.join("index.json.bak")).and_then(|m| m.modified()).ok();
    for e in rd.flatten() {
        let older = kept.is_some_and(|k| e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t <= k));
        let name = e.file_name().to_string_lossy().into_owned();
        let orphan_thumb = !older && name.strip_suffix(".t.jpg").is_some_and(|id| !list.iter().any(|i| i.id == id || i.file == name));
        let empty = e.metadata().is_ok_and(|m| m.is_file() && m.len() == 0) && !name.starts_with("index.json");
        let part = name.starts_with(".beam-") && name.ends_with(".part"); // an unfinished phone upload
        if orphan_thumb || empty || part {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

pub fn spawn(app: AppHandle) {
    let old = app.path().app_config_dir().ok().map(|p| p.join("shelf"));
    if let Ok(d) = dir(&app) {
        let found = open(old.as_deref(), &d, &mut wait());
        if let Some(found) = found {
            let mut list = items(&app);
            *list = found;
            commit(&app, &mut list); // expired ones go here
        }
        retry(app.clone());
    }
    clip::spawn(app);
}

/// Once a second: reads a held index again, or writes a list that could not be saved. Idle otherwise.
fn retry(app: AppHandle) {
    std::thread::spawn(move || {
        for second in 0u64..=u64::MAX {
            std::thread::sleep(std::time::Duration::from_secs(1));
            {
                let w = wait();
                // The old folder is tried less often: each try works on its files under the shelf lock.
                if (!w.on() && !w.unsaved) || (w.old.is_some() && !second.is_multiple_of(10)) {
                    continue;
                }
            }
            let Ok(d) = dir(&app) else { continue };
            // A held index is probed without the shelf lock.
            let unread = wait().unread;
            if unread && matches!(datafile::read::<Index>(&d.join("index.json")), Err(Fail::Held(_))) {
                continue;
            }
            let done = {
                let mut list = items(&app);
                let mut w = wait();
                commit_to(&d, &mut list, &mut w);
                !w.on() && !w.unsaved
            };
            if done {
                let _ = app.emit("shelf", ()); // after both locks
            }
        }
    });
}

/// At exit: one more try for a list that is not on disk.
pub fn flush(app: &AppHandle) {
    {
        let w = wait();
        if !w.on() && !w.unsaved {
            return;
        }
    }
    let Ok(d) = dir(app) else { return };
    let mut list = items(app);
    commit_to(&d, &mut list, &mut wait());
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
        let waiting = wait().on();
        if waiting {
            let back = settle(&d, &mut list, &mut wait());
            if back {
                commit(&app, &mut list); // the index is free again: the old items come back
            }
        } else if list.iter().any(|i| !i.pinned && i.kind != "note" && now - i.at > MAX_AGE_MS) {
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
    delete_in(&d, &mut list, &mut wait(), &id)?;
    let _ = app.emit("shelf", ());
    Ok(())
}

#[tauri::command(async)]
pub fn shelf_pin(app: AppHandle, id: String, on: bool) -> Result<(), String> {
    let d = dir(&app)?;
    let mut list = items(&app);
    let readable = settle(&d, &mut list, &mut wait());
    let found = list.iter_mut().find(|i| i.id == id).map(|i| i.pinned = on);
    if readable {
        wait().unsaved = !save_index(&d, &list); // also without the item: what settle() just merged must be written
    }
    found.ok_or("That item is gone.")?;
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
        let mut w = Wait::default();
        assert_eq!(load_index(&d, &mut w), Some(list));
        std::fs::write(d.join("index.json"), "{ not json").unwrap();
        assert!(load_index(&d, &mut w).is_none() && !w.on());
        assert!(d.join("index.json.bak").is_file());
        assert!(!d.join("index.json").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A temp folder with "a" (picture and thumbnail) and an index that lists it.
    fn shelf_with_a(name: &str) -> (PathBuf, PathBuf, String) {
        let root = std::env::temp_dir().join(format!("mimi-shelf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let d = root.join("shelf");
        std::fs::create_dir_all(&d).unwrap();
        for f in ["a.png", "a.t.jpg"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        let index = serde_json::to_string(&Index { v: 1, items: vec![it("a", 4_102_444_800_000, 1, false, "shot")] }).unwrap();
        std::fs::write(d.join("index.json"), &index).unwrap();
        (root, d, index)
    }

    fn note(id: &str) -> Item {
        let mut n = it(id, 4_102_444_800_000, 0, false, "note");
        n.file = String::new();
        n
    }

    fn ids(list: &[Item]) -> Vec<&str> {
        list.iter().map(|i| i.id.as_str()).collect()
    }

    #[cfg(windows)]
    fn hold(p: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).share_mode(0).open(p).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_index_is_not_an_empty_shelf() {
        use std::io::Read;
        let (root, d, index) = shelf_with_a("locked");
        let mut lock = hold(&d.join("index.json"));
        let mut w = Wait::default();
        let mut list = open(None, &d, &mut w).unwrap_or_default();
        assert!(d.join("a.t.jpg").exists(), "the thumbnail of an unread item is not swept");
        list.insert(0, note("n"));
        commit_to(&d, &mut list, &mut w);
        let mut held = String::new();
        lock.read_to_string(&mut held).unwrap();
        assert_eq!(held, index, "nothing was written over the locked index");
        drop(lock);
        commit_to(&d, &mut list, &mut w);
        assert_eq!(ids(&list), ["n", "a"]);
        assert_eq!(load_index(&d, &mut w).map(|l| l.len()), Some(2));
        assert!(!d.join("index.json.bak").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_damaged_index_keeps_its_thumbnails() {
        let (root, d, _) = shelf_with_a("damaged");
        let old: &[u8] = b"{\"items\":[\xff";
        std::fs::write(d.join("index.json"), old).unwrap();
        let mut w = Wait::default();
        let mut list = open(None, &d, &mut w).unwrap_or_default();
        assert!(d.join("a.t.jpg").exists(), "not swept at this start");
        list.push(note("n"));
        commit_to(&d, &mut list, &mut w);
        assert_eq!(std::fs::read(d.join("index.json.bak")).unwrap(), old);
        open(None, &d, &mut Wait::default());
        assert!(d.join("a.t.jpg").exists(), "not swept at the next start either");
        let _ = std::fs::remove_dir_all(root);
    }

    /// The old Roaming folder is `old`, the new local one `new`.
    #[cfg(windows)]
    fn held_during_the_move(name: &str, held: &str) {
        let (root, old, _) = shelf_with_a(name);
        let new = root.join("local");
        std::fs::create_dir_all(&new).unwrap();
        let lock = hold(&old.join(held));
        let mut w = Wait::default();
        let mut list = open(Some(&old), &new, &mut w).unwrap_or_default();
        list.insert(0, note("n"));
        commit_to(&new, &mut list, &mut w);
        assert!(!new.join("index.json").exists(), "no new index blocks the move while {held} is held");
        drop(lock);
        commit_to(&new, &mut list, &mut w);
        assert_eq!(ids(&list), ["n", "a"]);
        assert!(new.join("a.png").is_file() && new.join("a.t.jpg").is_file() && !old.join("index.json").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_the_list_does_not_name_does_not_block_the_move() {
        let (root, old, _) = shelf_with_a("move-unlisted");
        let new = root.join("local");
        std::fs::write(old.join("left.tmp"), "x").unwrap();
        let lock = hold(&old.join("left.tmp"));
        let mut w = Wait::default();
        let list = open(Some(&old), &new, &mut w).unwrap_or_default();
        assert_eq!(ids(&list), ["a"]);
        assert!(!w.on() && new.join("index.json").is_file());
        drop(lock);
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn a_held_old_index_is_not_lost_in_the_move() {
        held_during_the_move("move-index", "index.json");
    }

    #[cfg(windows)]
    #[test]
    fn a_held_picture_keeps_its_item_in_the_move() {
        held_during_the_move("move-picture", "a.png");
    }

    #[cfg(windows)]
    #[test]
    fn a_delete_that_could_not_be_saved_is_written_later() {
        use std::os::windows::fs::OpenOptionsExt;
        let (root, d, _) = shelf_with_a("unsaved");
        let mut w = Wait::default();
        let mut list = open(None, &d, &mut w).unwrap_or_default();
        // Held after a good load: others may read it, not replace it.
        let lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(d.join("index.json")).unwrap();
        delete_in(&d, &mut list, &mut w, "a").unwrap();
        assert!(w.unsaved);
        drop(lock);
        commit_to(&d, &mut list, &mut w);
        assert!(!w.unsaved);
        assert_eq!(load_index(&d, &mut w).map(|l| l.len()), Some(0));
        let _ = std::fs::remove_dir_all(root);
    }

    /// The old code removed the files too, but its next save then dropped the held item "a".
    #[cfg(windows)]
    #[test]
    fn a_delete_while_the_index_is_held_is_final() {
        let (root, d, _) = shelf_with_a("delete");
        let lock = hold(&d.join("index.json"));
        let mut w = Wait::default();
        open(None, &d, &mut w);
        for f in ["b.png", "b.t.jpg"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        let mut list = vec![it("b", 4_102_444_800_000, 1, false, "shot")];
        delete_in(&d, &mut list, &mut w, "b").unwrap();
        assert!(!d.join("b.png").exists() && !d.join("b.t.jpg").exists(), "the files are gone");
        drop(lock);
        commit_to(&d, &mut list, &mut w);
        assert_eq!(ids(&list), ["a"], "it does not come back");
        let _ = std::fs::remove_dir_all(root);
    }

    /// A listed file whose name looks like a thumbnail (an older phone upload, a converted "x.t.png") is not swept.
    #[test]
    fn sweep_keeps_listed_files() {
        let d = std::env::temp_dir().join(format!("mimi-shelf-sweep-{}", new_id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in ["Phone x.t.jpg", "orphan.t.jpg"] {
            std::fs::write(d.join(f), "x").unwrap();
        }
        let mut item = it("a", 5, 1, false, "file");
        item.file = "Phone x.t.jpg".into();
        sweep(&d, &[item]);
        assert!(d.join("Phone x.t.jpg").is_file() && !d.join("orphan.t.jpg").exists());
        let _ = std::fs::remove_dir_all(d);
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
        assert_eq!(load_index(&new, &mut Wait::default()), Some(list), "pins and notes kept");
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
