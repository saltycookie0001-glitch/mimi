//! A note added while the index is held is written soon after the release, with no other shelf call.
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

#[test]
fn the_index_is_written_without_another_call() {
    let root = temp("shelf-retry");
    std::fs::create_dir_all(root.join("shelf")).unwrap();
    let path = root.join("shelf/index.json");
    std::fs::write(&path, r#"{"v":1,"items":[]}"#).unwrap();
    let lock = hold(&path, 0);
    shelf::open_shelf(&root.join("config"), &root, &emit());
    notes::shelf_add_note("keep me".into()).unwrap();
    drop(lock);
    let saved = || std::fs::read_to_string(&path).unwrap().contains("keep me");
    for _ in 0..50 {
        if saved() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(saved());
    let _ = std::fs::remove_dir_all(root);
}
