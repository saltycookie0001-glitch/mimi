//! The old index is held at the start and released later: what was added in that run is saved, with no restart.
#![cfg(windows)]

use mimi_core::events::Emit;
use mimi_core::shelf::{self, notes};
use std::os::windows::fs::OpenOptionsExt;
use std::sync::Arc;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hold(p: &std::path::Path, share: u32) -> std::fs::File {
    std::fs::OpenOptions::new().read(true).share_mode(share).open(p).unwrap()
}

fn emit() -> Emit {
    Arc::new(|_, _| {})
}

fn ids() -> Vec<String> {
    shelf::shelf_list().iter().map(|v| serde_json::to_value(v).unwrap()["id"].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_note_made_during_a_held_move_reaches_the_index() {
    let root = temp("shelf-move-release");
    let old = root.join("config").join("shelf");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("a.png"), "x").unwrap();
    std::fs::write(old.join("index.json"), r#"{"v":1,"items":[{"id":"a","kind":"shot","name":"a.png","file":"a.png","w":4,"h":2,"bytes":1,"at":4102444800000,"pinned":true}]}"#).unwrap();
    let lock = hold(&old.join("index.json"), 0);
    shelf::open_shelf(&root.join("config"), &root, &emit());
    let note = notes::shelf_add_note("while held".into()).unwrap();
    drop(lock);
    assert_eq!(ids(), [note.id.as_str(), "a"]);
    let saved = std::fs::read_to_string(root.join("shelf/index.json")).unwrap();
    assert!(saved.contains("while held") && saved.contains(r#""id":"a""#), "{saved}");
    let _ = std::fs::remove_dir_all(root);
}
