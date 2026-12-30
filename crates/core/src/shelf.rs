//! Screenshot shelf: Win+Shift+S snips (and Snipping Tool autosaves) land on a shelf in Mimi.
//! Copies live in %APPDATA%\com.mimi.island\shelf\ (index.json + files + thumbnails); Mimi never
//! touches the owner's originals. clip.rs watches, the host drags files out, ocr.rs reads text.

pub mod beam;
pub mod clip;
pub mod notes;
pub mod ocr;
mod save;
mod view;

pub use save::{SaveState, flush_pending, save_state};
pub use view::{qr_modules, shelf_items, thumb_rgba};

use crate::convert::{self, run};
use crate::convert_setup::fresh_path;
use crate::datafile::{self, Fail};
use crate::events::{Emit, send};
use crate::host::{Open, Opener};
use chrono::Local;
use save::{commit, forget_parked, join, repark, retry, say, unpark, write_index};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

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

#[derive(Serialize, Deserialize)]
struct Index {
    v: u32,
    /// The second file (save::park) whose items this list has had.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    took: String,
    items: Vec<Item>,
}

static ITEMS: Mutex<Vec<Item>> = Mutex::new(Vec::new());
/// The host's local app data folder and event callback (the app had both in its AppHandle).
static HOST: OnceLock<(PathBuf, Emit)> = OnceLock::new();

fn items() -> std::sync::MutexGuard<'static, Vec<Item>> {
    ITEMS.lock().unwrap_or_else(|e| e.into_inner())
}

fn emit<T: Serialize + ?Sized>(name: &str, payload: &T) {
    if let Some((_, e)) = HOST.get() {
        send(e, name, payload);
    }
}

/// Screenshots are bulky and rebuildable, so they live in the local (not roaming) app folder.
pub(super) fn dir() -> Result<PathBuf, String> {
    let d = HOST.get().ok_or("no data folder")?.0.join("shelf");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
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

/// index.json could not be loaded and is still in place: settle() runs before any write, and nothing is deleted.
static UNREAD: AtomicBool = AtomicBool::new(false);
/// The old Roaming index has not moved: nothing is written over or cleaned up until it has (settle() tries again).
static STUCK: AtomicBool = AtomicBool::new(false);
/// The old Roaming shelf folder, for that retry.
static OLD: OnceLock<PathBuf> = OnceLock::new();
fn usable(list: Vec<Item>) -> Vec<Item> {
    list.into_iter().filter(|i| safe_id(&i.id) && (i.file.is_empty() || safe_name(&i.file))).collect()
}

/// Drop items whose file is gone.
fn present(dir: &Path, list: &mut Vec<Item>) {
    list.retain(|i| i.file.is_empty() || dir.join(&i.file).is_file());
}

/// Reads again an index that could not be loaded; its items join the ones added since (newest first).
/// false: it is still in place, so nothing may be written or deleted.
fn settle(list: &mut Vec<Item>) -> bool {
    if STUCK.load(Ordering::SeqCst) {
        let (Ok(d), Some(old)) = (dir(), OLD.get()) else { return false };
        migrate(old, &d);
        if stuck(old, &d) {
            return false;
        }
        UNREAD.store(true, Ordering::SeqCst); // the moved index is read below
        STUCK.store(false, Ordering::SeqCst);
    }
    if !UNREAD.load(Ordering::SeqCst) {
        return true;
    }
    let Ok(d) = dir() else { return false };
    if unpark(&d, list).is_err() {
        return false;
    }
    let p = d.join("index.json");
    match datafile::read::<Index>(&p) {
        Ok(Some(i)) => {
            let mut old = usable(i.items);
            present(&d, &mut old);
            join(list, &i.took, old);
        }
        Ok(None) => {}
        Err(Fail::Held(_)) => return false,
        Err(Fail::Damaged(_)) => {
            if !datafile::keep(&p) {
                return false;
            }
        }
    }
    UNREAD.store(false, Ordering::SeqCst);
    true
}

fn waiting() -> bool {
    UNREAD.load(Ordering::SeqCst) || STUCK.load(Ordering::SeqCst)
}

/// The read at start. Only a list that was read (or that never existed) may drive a clean-up.
fn load(d: &Path) {
    let p = d.join("index.json");
    let mut mem = items();
    UNREAD.store(false, Ordering::SeqCst);
    forget_parked();
    match datafile::read_at_start::<Index>(&p) {
        Ok(found) => {
            // What the last run could not write comes first.
            let mut list = Vec::new();
            if unpark(d, &mut list).is_err() {
                mem.clear();
                UNREAD.store(true, Ordering::SeqCst);
                return;
            }
            if let Some(i) = found {
                join(&mut list, &i.took, usable(i.items));
            }
            present(d, &mut list);
            sweep(d, &list);
            *mem = list;
            commit(&mut mem); // expired ones go here
        }
        Err(Fail::Held(e)) => {
            eprintln!("mimi: shelf index cannot be read ({e}); nothing is written or deleted until it can");
            mem.clear();
            UNREAD.store(true, Ordering::SeqCst);
            let _ = unpark(d, &mut mem);
            say(&mem);
        }
        // Keep a damaged file for repair; never write an empty list over it.
        Err(Fail::Damaged(e)) => {
            eprintln!("mimi: shelf index is damaged ({e}); kept as index.json.bak");
            mem.clear();
            let parked = unpark(d, &mut mem); // before the move: it compares the second file's time with this one
            let kept = datafile::keep(&p);
            UNREAD.store(!kept || parked.is_err(), Ordering::SeqCst); // else a write now would leave parked items behind
            if kept && parked.is_ok() && !mem.is_empty() {
                commit(&mut mem); // the parked items are the only list now
            }
        }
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

/// JPEG thumbnail, 176x112 at most.
fn thumb_jpeg(img: &image::DynamicImage) -> Option<Vec<u8>> {
    let t = img.thumbnail(176, 112).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80).encode_image(&t).ok()?;
    Some(out)
}

/// Adds a picture (PNG or JPEG bytes) to the shelf as a copy. Returns (w, h).
pub(super) fn add_image(bytes: &[u8], ext: &str) -> Result<(u32, u32), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let (w, h) = (img.width(), img.height());
    let d = dir()?;
    let id = new_id();
    let stem = format!("Mimi shot {}", Local::now().format("%Y-%m-%d %H-%M-%S"));
    // create_new: two snips in the same second can never take the same file.
    let mut n = 1;
    let file = loop {
        let name = if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") };
        match std::fs::OpenOptions::new().write(true).create_new(true).open(d.join(&name)) {
            Ok(mut f) => {
                if let Err(e) = std::io::Write::write_all(&mut f, bytes) {
                    drop(f);
                    let _ = std::fs::remove_file(d.join(&name)); // ours, and only half there
                    return Err(e.to_string());
                }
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
    let mut list = items();
    list.insert(0, item);
    commit(&mut list);
    drop(list);
    emit("shelf-new", &id);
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

/// The folders and the callback, without the load and the watchers (tests).
pub fn init(local: &Path, emit: &Emit) {
    let _ = HOST.set((local.to_path_buf(), emit.clone()));
}

/// `config`: the app's config folder (old shelf). `local`: its local data folder. Loads the shelf, without the watchers.
pub fn open_shelf(config: &Path, local: &Path, emit: &Emit) {
    init(local, emit);
    let old = config.join("shelf");
    let lock = items(); // a running retry() must not move the old files at the same time
    let _ = OLD.set(old.clone());
    migrate(&old, &local.join("shelf"));
    let d = dir();
    STUCK.store(d.as_ref().is_ok_and(|d| stuck(&old, d)), Ordering::SeqCst);
    drop(lock);
    if let Ok(d) = d {
        if STUCK.load(Ordering::SeqCst) {
            // The last run may have parked items here: this exit must not leave them out.
            let mut list = items();
            let _ = unpark(&d, &mut list);
            say(&list);
        } else {
            load(&d);
        }
    }
    retry();
}

/// open_shelf, then the clipboard and folder watchers.
pub fn spawn(config: &Path, local: &Path, emit: &Emit) {
    open_shelf(config, local, emit);
    clip::spawn();
}

fn find(id: &str) -> Result<Item, String> {
    items().iter().find(|i| i.id == id).cloned().ok_or_else(|| "That item is gone.".to_string())
}

fn thumb_of(d: &Path, i: &Item) -> String {
    match std::fs::read(d.join(format!("{}.t.jpg", i.id))) {
        Ok(b) => format!("data:image/jpeg;base64,{}", crate::media::base64(&b)),
        Err(_) => String::new(),
    }
}

pub fn shelf_list() -> Vec<ItemView> {
    let Ok(d) = dir() else { return Vec::new() };
    let mut list = shelf_items();
    list.retain(|i| i.file.is_empty() || d.join(&i.file).is_file());
    list.into_iter().map(|i| ItemView { thumb: thumb_of(&d, &i), item: i }).collect()
}

pub fn shelf_delete(id: String) -> Result<(), String> {
    let d = dir()?;
    let mut list = items();
    let pos = list.iter().position(|i| i.id == id).ok_or("That item is gone.")?;
    let gone = list.remove(pos);
    remove_files(&d, &gone); // also while the index is held or cannot be written: the user's delete is final
    if settle(&mut list) {
        list.retain(|i| i.id != gone.id); // a late read brought the file's copy back
        write_index(&d, &list);
    } else {
        say(&list);
    }
    repark(&d, &list);
    emit("shelf", &());
    Ok(())
}

pub fn shelf_pin(id: String, on: bool) -> Result<(), String> {
    let d = dir()?;
    let mut list = items();
    let readable = settle(&mut list);
    let found = list.iter_mut().find(|i| i.id == id).map(|i| i.pinned = on);
    if readable {
        write_index(&d, &list); // also without the item: what settle() just merged must be written
    }
    found.ok_or("That item is gone.")?;
    emit("shelf", &());
    Ok(())
}

pub fn shelf_enable(on: bool) {
    WATCH.store(on, Ordering::Relaxed);
}

/// The real state of the watchers, for the Settings switch.
pub fn shelf_watching() -> bool {
    WATCH.load(Ordering::Relaxed)
}

/// The picture file of a shot or file item (png or jpg only).
pub(super) fn picture(id: &str) -> Result<(Item, PathBuf), String> {
    let it = find(id)?;
    let ext = Path::new(&it.file).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if it.kind == "note" || !["png", "jpg", "jpeg"].contains(&ext.as_str()) || !safe_name(&it.file) {
        return Err("Not a picture.".into());
    }
    let p = dir()?.join(&it.file);
    Ok((it, p))
}

/// JPG or PDF copy of a picture. The result becomes a new shelf item.
pub async fn shelf_convert(id: String, target: String) -> Result<(), String> {
    if target != "jpg" && target != "pdf" {
        return Err("Unknown file type.".into());
    }
    let (src, input) = picture(&id)?;
    let out = convert::reserve(&input, &target)?;
    let (worker, path) = (out.clone(), fresh_path());
    match crate::async_runtime::spawn_blocking(move || run::convert(&input, &worker, &path)).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(e),
        Err(e) => {
            let _ = std::fs::remove_file(&out);
            return Err(e.to_string());
        }
    }
    let d = dir()?;
    let new_id = new_id();
    let _ = std::fs::copy(d.join(format!("{}.t.jpg", src.id)), d.join(format!("{new_id}.t.jpg")));
    let file = out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let bytes = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
    let item = Item { id: new_id, kind: "file".into(), name: file.clone(), file, w: src.w, h: src.h, bytes, at: Local::now().timestamp_millis(), text: String::new(), pinned: false };
    let mut list = items();
    list.insert(0, item);
    commit(&mut list);
    Ok(())
}

pub fn shelf_open(open: &Opener, id: String) -> Result<(), String> {
    let it = find(&id)?;
    let ext = Path::new(&it.file).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if !safe_name(&it.file) || !["png", "jpg", "jpeg", "pdf"].contains(&ext.as_str()) {
        return Err("Nothing to open.".into());
    }
    let p = dir()?.join(&it.file);
    open(Open::Path(p))
}

/// The file the host drags out of the window (the native drag stays with the window).
pub fn drag_path(id: String) -> Result<PathBuf, String> {
    let it = find(&id)?;
    if !safe_name(&it.file) {
        return Err("Nothing to drag.".into());
    }
    Ok(dir()?.join(&it.file))
}

#[cfg(test)]
mod tests {
    use super::save::save_index;
    use super::*;

    /// One test for the statics: a temp folder, no watcher (`init`, not `spawn`).
    #[test]
    fn events_and_opening_in_a_temp_shelf() {
        let tmp = std::env::temp_dir().join(format!("mimi-shelf-events-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (emit, seen) = crate::events::recorder();
        let (open, asked) = crate::host::recorder();
        init(&tmp, &emit);
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(4, 2).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        assert_eq!(add_image(&png, "png"), Ok((4, 2)));
        let shot = items()[0].clone();
        assert_eq!(seen(), ["shelf null".to_string(), format!("shelf-new \"{}\"", shot.id)]);
        let note = notes::shelf_add_note("call mum".into()).unwrap();
        assert_eq!(shelf_open(&open, note.id.clone()), Err("Nothing to open.".into()));
        assert_eq!(shelf_open(&open, "gone".into()), Err("That item is gone.".into()));
        assert!(asked().is_empty());
        shelf_open(&open, shot.id.clone()).unwrap();
        assert_eq!(asked(), [Open::Path(tmp.join("shelf").join(&shot.file))]);
        shelf_pin(shot.id.clone(), true).unwrap();
        shelf_delete(note.id).unwrap();
        assert_eq!(seen()[2..], ["shelf null", "shelf null", "shelf null"]);
        assert_eq!(shelf_list().len(), 1);
        delete_while_held(&tmp.join("shelf"), &png);
        let _ = std::fs::remove_dir_all(tmp);
    }

    /// A delete removes the files also while index.json is held (run inside the test above: it shares its folder).
    #[cfg(windows)]
    fn delete_while_held(d: &Path, png: &[u8]) {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::write(d.join("index.json"), r#"{"v":1,"items":[]}"#).unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(d.join("index.json")).unwrap();
        load(d);
        add_image(png, "png").unwrap();
        let it = items()[0].clone();
        shelf_delete(it.id.clone()).unwrap();
        assert!(!d.join(&it.file).exists() && !d.join(format!("{}.t.jpg", it.id)).exists(), "the files are gone");
        drop(lock);
        assert!(shelf_list().is_empty(), "it does not come back");
    }

    #[cfg(not(windows))]
    fn delete_while_held(_: &Path, _: &[u8]) {}

    #[cfg(windows)]
    #[test]
    fn a_file_the_list_does_not_name_does_not_block_the_move() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = std::env::temp_dir().join(format!("mimi-shelf-unlisted-{}", new_id()));
        let (old, new) = (root.join("old"), root.join("new"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("index.json"), r#"{"v":1,"items":[]}"#).unwrap();
        std::fs::write(old.join("left.tmp"), "x").unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(old.join("left.tmp")).unwrap();
        assert!(migrate(&old, &new) && new.join("index.json").is_file());
        drop(lock);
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

    fn it(id: &str, at: i64, bytes: u64, pinned: bool, kind: &str) -> Item {
        Item { id: id.into(), kind: kind.into(), name: id.into(), file: format!("{id}.png"), w: 1, h: 1, bytes, at, text: String::new(), pinned }
    }

    fn read_items(d: &Path) -> Vec<Item> {
        match datafile::read::<Index>(&d.join("index.json")) {
            Ok(Some(i)) => usable(i.items),
            _ => panic!("no index"),
        }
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
        save_index(&old, &list).unwrap();
        std::fs::write(old.join("a.png"), b"png").unwrap();
        std::fs::write(old.join("a.t.jpg"), b"jpg").unwrap();
        assert!(migrate(&old, &new));
        assert_eq!(read_items(&new), list, "pins and notes kept");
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
