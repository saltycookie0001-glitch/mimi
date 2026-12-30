//! A list that was read drives the normal clean-up.
#![allow(dead_code, unused_imports)] // the helpers are the same in the four shelf tests

use mimi_core::events::Emit;
use mimi_core::shelf::{self, notes};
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
fn a_read_list_cleans_up() {
    let (root, dir, index) = temp("shelf-cleanup");
    std::fs::write(dir.join("index.json"), index).unwrap();
    open(&root);
    assert_eq!(ids(), ["a"]);
    for f in ["a.png", "a.t.jpg"] {
        assert!(dir.join(f).exists(), "{f} was deleted");
    }
    for f in ["old.png", "old.t.jpg", "orphan.t.jpg", "empty.pdf", ".beam-1.part"] {
        assert!(!dir.join(f).exists(), "{f} is still there");
    }
    let _ = std::fs::remove_dir_all(root);
}
