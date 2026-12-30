//! A failed write is tried again with no other shelf call.

use mimi_core::events::Emit;
use mimi_core::shelf::{self, SaveState, notes};
use std::sync::Arc;
use std::time::Duration;

#[test]
fn a_failed_write_is_retried() {
    let root = std::env::temp_dir().join(format!("mimi-shelf-saveretry-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("shelf");
    std::fs::create_dir_all(dir.join("index.json.tmp")).unwrap();
    let emit: Emit = Arc::new(|_, _| {});
    shelf::open_shelf(&root.join("no-config"), &root, &emit);
    notes::shelf_add_note("keep me".into()).unwrap();
    assert_eq!(shelf::save_state(), SaveState::Failed);
    std::fs::remove_dir(dir.join("index.json.tmp")).unwrap();
    for _ in 0..80 {
        if shelf::save_state() == SaveState::Saved {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(std::fs::read_to_string(dir.join("index.json")).unwrap().contains("keep me"));
    let _ = std::fs::remove_dir_all(root);
}
