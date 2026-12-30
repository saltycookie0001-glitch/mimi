//! index.json that is not UTF-8 is a damaged file: it is kept as .bak and no file is deleted.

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
fn an_index_that_is_not_utf8_keeps_every_file() {
    let (root, dir, _) = temp("shelf-utf8");
    let bad: &[u8] = b"{\"v\":1,\"items\":[\xff";
    std::fs::write(dir.join("index.json"), bad).unwrap();
    open(&root);
    all_there(&dir);
    let note = notes::shelf_add_note("new".into()).unwrap();
    assert_eq!(std::fs::read(dir.join("index.json.bak")).unwrap(), bad);
    assert_eq!(ids(), [note.id.as_str()]);
    all_there(&dir);
    // The next start reads a good, short list: the thumbnails of the kept items must still be there.
    open(&root);
    assert_eq!(ids(), [note.id.as_str()]);
    for f in ["a.png", "a.t.jpg", "old.png", "old.t.jpg"] {
        assert!(dir.join(f).exists(), "{f} was deleted");
    }
    let _ = std::fs::remove_dir_all(root);
}
