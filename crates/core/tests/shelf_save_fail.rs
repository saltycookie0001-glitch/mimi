//! index.json cannot be written (a folder sits at the temp name): no picture is deleted, the state says so, no stream
//! of events, and the exit flush writes once the fault is gone.

use mimi_core::events::{Emit, flush};
use mimi_core::shelf::{self, SaveState, notes};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn item(id: &str, at: u64) -> String {
    format!(r#"{{"id":"{id}","kind":"shot","name":"{id}.png","file":"{id}.png","w":1,"h":1,"bytes":1,"at":{at}}}"#)
}

#[test]
fn a_failed_write_deletes_nothing() {
    let root = std::env::temp_dir().join(format!("mimi-shelf-savefail-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("shelf");
    std::fs::create_dir_all(dir.join("index.json.tmp")).unwrap();
    for f in ["new.png", "old.png"] {
        std::fs::write(dir.join(f), "x").unwrap();
    }
    let index = format!(r#"{{"v":1,"items":[{},{}]}}"#, item("new", 4_102_444_800_000), item("old", 1));
    std::fs::write(dir.join("index.json"), &index).unwrap();

    static EVENTS: AtomicUsize = AtomicUsize::new(0);
    let emit: Emit = Arc::new(|_, _| {
        EVENTS.fetch_add(1, Ordering::SeqCst);
    });
    shelf::open_shelf(&root.join("no-config"), &root, &emit);
    assert_eq!(shelf::save_state(), SaveState::Failed);
    assert!(dir.join("old.png").exists(), "the expired picture stays while the list cannot be written");
    assert_eq!(std::fs::read_to_string(dir.join("index.json")).unwrap(), index, "the old index is intact");

    let note = notes::shelf_add_note("kept".into()).unwrap();
    let gone = notes::shelf_add_note("deleted".into()).unwrap();
    shelf::shelf_delete(gone.id).unwrap();
    assert!(flush(Duration::from_secs(5)));
    let before = EVENTS.load(Ordering::SeqCst);
    for _ in 0..5 {
        shelf::shelf_items(); // an expired item in the list must not start a write and an event on each read
    }
    std::thread::sleep(Duration::from_millis(2500)); // at least one retry fails in here
    assert!(flush(Duration::from_secs(5)));
    assert_eq!(EVENTS.load(Ordering::SeqCst), before, "no events while nothing changes");
    assert!(!shelf::flush_pending(Duration::from_millis(100)));
    assert!(dir.join("old.png").exists() && dir.join("new.png").exists());

    // The fault goes away while the exit call is already trying.
    let block = dir.join("index.json.tmp");
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300)); // the injected fault
        std::fs::remove_dir(block).unwrap();
    });
    assert!(shelf::flush_pending(Duration::from_millis(1500)), "the exit call writes");
    release.join().unwrap();
    let saved = std::fs::read_to_string(dir.join("index.json")).unwrap();
    assert!(saved.contains(&note.id) && !saved.contains("deleted") && !saved.contains("old.png"), "{saved}");
    assert!(!dir.join("old.png").exists() && dir.join("new.png").exists());
    assert_eq!(shelf::save_state(), SaveState::Saved);
    let _ = std::fs::remove_dir_all(root);
}
