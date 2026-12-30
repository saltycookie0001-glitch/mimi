//! index.json held by another program: nothing is written or deleted; then the old and the new items are both there.
#![cfg(windows)]

use mimi_core::events::Emit;
use mimi_core::shelf::{self, notes};
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const FILES: [&str; 6] = ["a.png", "a.t.jpg", "old.png", "old.t.jpg", "orphan.t.jpg", "empty.pdf"];

fn item(id: &str, at: u64) -> String {
    format!(r#"{{"id":"{id}","kind":"shot","name":"{id}.png","file":"{id}.png","w":1,"h":1,"bytes":1,"at":{at}}}"#)
}

/// "a" is fresh for ever, "old" is far past 14 days; an orphan thumbnail, an empty file and a half upload lie around.
fn temp(name: &str) -> (PathBuf, PathBuf, String) {
    let root = std::env::temp_dir().join(format!("mimi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("shelf");
    std::fs::create_dir_all(&dir).unwrap();
    for f in FILES {
        std::fs::write(dir.join(f), if f == "empty.pdf" { "" } else { "x" }).unwrap();
    }
    std::fs::write(dir.join(".beam-1.part"), "x").unwrap();
    (root, dir, format!(r#"{{"v":1,"items":[{},{}]}}"#, item("a", 4_102_444_800_000), item("old", 1)))
}

fn open(root: &Path) {
    let emit: Emit = Arc::new(|_, _| {});
    shelf::open_shelf(&root.join("no-config"), root, &emit);
}

fn ids() -> Vec<String> {
    shelf::shelf_list().iter().map(|v| serde_json::to_value(v).unwrap()["id"].as_str().unwrap().to_string()).collect()
}

fn all_there(dir: &Path) {
    for f in FILES.iter().chain([&".beam-1.part"]) {
        assert!(dir.join(f).exists(), "{f} was deleted");
    }
}

#[test]
fn a_locked_index_is_not_an_empty_shelf() {
    let (root, dir, index) = temp("shelf-locked");
    let path = dir.join("index.json");
    std::fs::write(&path, &index).unwrap();
    let mut lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    open(&root);
    let note = notes::shelf_add_note("while locked".into()).unwrap();
    shelf::shelf_pin(note.id.clone(), true).unwrap();
    let gone = notes::shelf_add_note("deleted".into()).unwrap();
    shelf::shelf_delete(gone.id).unwrap();
    assert_eq!(ids(), [note.id.as_str()]);
    all_there(&dir);
    let mut held = String::new();
    lock.read_to_string(&mut held).unwrap();
    assert_eq!(held, index, "nothing was written over the locked index");
    drop(lock);
    assert_eq!(ids(), [note.id.as_str(), "a"], "the list reads it again; the expired item goes now");
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("while locked") && saved.contains(r#""id":"a""#) && !saved.contains("deleted"), "{saved}");
    assert!(dir.join("a.png").exists() && dir.join("a.t.jpg").exists());
    assert!(!dir.join("old.png").exists(), "the normal expiry works again");
    assert!(!dir.join("index.json.bak").exists());
    let _ = std::fs::remove_dir_all(root);
}
