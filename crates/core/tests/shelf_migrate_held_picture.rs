//! One old picture is held during the move from the Roaming folder: the index stays put until that file has moved too.
#![cfg(windows)]

use mimi_core::events::Emit;
use mimi_core::shelf;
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
fn a_held_picture_keeps_its_item() {
    let root = temp("shelf-held-picture");
    let old = root.join("config").join("shelf");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("a.png"), "x").unwrap();
    std::fs::write(old.join("index.json"), r#"{"v":1,"items":[{"id":"a","kind":"shot","name":"a.png","file":"a.png","w":4,"h":2,"bytes":1,"at":4102444800000,"pinned":true}]}"#).unwrap();
    let lock = hold(&old.join("a.png"), 0);
    shelf::open_shelf(&root.join("config"), &root, &emit());
    assert!(!root.join("shelf/index.json").exists(), "the index waits for the picture");
    assert!(old.join("index.json").is_file());
    drop(lock);
    assert_eq!(ids(), ["a"], "the pinned item is back");
    assert!(root.join("shelf/a.png").is_file() && !old.join("index.json").exists());
    let _ = std::fs::remove_dir_all(root);
}
