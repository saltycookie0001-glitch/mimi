//! An old Roaming index that another program holds at the move: nothing is written or deleted, and the next start finishes.
#![cfg(windows)]
#![allow(dead_code)]

use mimi_core::events::Emit;
use mimi_core::shelf::{self, notes};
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
fn a_held_old_index_stops_the_move_cleanly() {
    let (root, dir, index) = temp("shelf-migrate");
    let old = root.join("config").join("shelf");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("index.json"), &index).unwrap();
    let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(old.join("index.json")).unwrap();
    let emit: Emit = Arc::new(|_, _| {});
    shelf::open_shelf(&root.join("config"), &root, &emit);
    let note = notes::shelf_add_note("while held".into()).unwrap();
    all_there(&dir);
    assert!(!dir.join("index.json").exists(), "no empty index blocks the move");
    drop(lock);
    assert_eq!(ids(), [note.id.as_str(), "a"]);
    assert!(dir.join("a.t.jpg").exists() && !old.join("index.json").exists());
    let _ = std::fs::remove_dir_all(root);
}
