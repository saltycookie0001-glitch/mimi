//! Mimi ends while index.json is held or cannot be written: the next start has the change. Each run is a process of
//! its own (the test starts itself): the shelf is global, and only the end of the process ends the run.
#![cfg(windows)]

use mimi_core::events::Emit;
use mimi_core::shelf::{self, notes};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const ENV: &str = "MIMI_TEST_SHELF_RUN";

fn emit() -> Emit {
    Arc::new(|_, _| {})
}

fn texts() -> Vec<String> {
    let mut v: Vec<String> = shelf::shelf_items().into_iter().map(|i| i.text).collect();
    v.sort();
    v
}

fn open(root: &Path) {
    shelf::open_shelf(&root.join("no-config"), root, &emit());
}

fn hold(root: &Path, file: &str) -> std::fs::File {
    std::fs::OpenOptions::new().read(true).share_mode(0).open(root.join("shelf").join(file)).unwrap()
}

/// One run of Mimi that ends with something not in index.json.
fn child(what: &str, root: &Path) {
    match what {
        // The list is held from the start to the end.
        "held" => {
            let _lock = hold(root, "index.json");
            open(root);
            notes::shelf_add_note("added".into()).unwrap();
            let gone = notes::shelf_add_note("added and deleted".into()).unwrap();
            shelf::shelf_delete(gone.id).unwrap();
            assert!(!shelf::flush_pending(Duration::from_millis(200)), "the list is not written: said");
        }
        // Held again: what the first run left must stay, with what this one adds.
        "held-again" => {
            let _lock = hold(root, "index.json");
            open(root);
            assert_eq!(texts(), ["added"]);
            notes::shelf_add_note("added later".into()).unwrap();
            assert!(!shelf::flush_pending(Duration::from_millis(200)));
        }
        // The list was read, but no write works: memory is the newer list, with a delete.
        "failed" => {
            open(root);
            std::fs::create_dir_all(root.join("shelf/index.json.tmp")).unwrap();
            let old = shelf::shelf_items().into_iter().find(|i| i.text == "old").unwrap();
            shelf::shelf_delete(old.id).unwrap();
            notes::shelf_add_note("added".into()).unwrap();
            assert!(!shelf::flush_pending(Duration::from_millis(200)));
            std::fs::remove_dir(root.join("shelf/index.json.tmp")).unwrap();
            std::process::exit(0); // before the retry thread writes it
        }
        // The second file is held at the start: it is not replaced, index.json waits for it, then both are written.
        "parked-held" => {
            let lock = hold(root, "index.pending.json");
            open(root);
            notes::shelf_add_note("added later".into()).unwrap();
            assert!(!shelf::flush_pending(Duration::from_millis(200)));
            let index = std::fs::read_to_string(root.join("shelf/index.json")).unwrap();
            assert!(!index.contains("added later"), "index.json waits: {index}");
            drop(lock);
            let end = std::time::Instant::now() + Duration::from_secs(15);
            while root.join("shelf/index.pending.json").exists() {
                assert!(std::time::Instant::now() < end, "never written");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        // The second file can be read but not removed: it stays beside a newer index.json.
        "stale" => {
            let _lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(root.join("shelf/index.pending.json")).unwrap();
            open(root);
            let added = shelf::shelf_items().into_iter().find(|i| i.text == "added").unwrap();
            shelf::shelf_delete(added.id).unwrap();
            notes::shelf_add_note("new".into()).unwrap();
            assert!(std::fs::read_to_string(root.join("shelf/index.json")).unwrap().contains("new"));
        }
        // A damaged index, and the second file held: nothing is written until the second file is read.
        "damaged-held" => {
            std::fs::write(root.join("shelf/index.json"), "{broken").unwrap();
            let lock = hold(root, "index.pending.json");
            open(root);
            notes::shelf_add_note("added later".into()).unwrap();
            assert!(!root.join("shelf/index.json").exists(), "nothing is written before the second file is read");
            drop(lock);
            let end = std::time::Instant::now() + Duration::from_secs(15);
            while root.join("shelf/index.pending.json").exists() {
                assert!(std::time::Instant::now() < end, "never written");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        // The old Roaming list cannot be moved from start to end.
        "stuck-1" | "stuck-2" => {
            let _lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(root.join("no-config/shelf/index.json")).unwrap();
            open(root);
            notes::shelf_add_note(what.into()).unwrap();
            assert!(!shelf::flush_pending(Duration::from_millis(200)));
        }
        // Ends without the exit save (a crash), with the list held: a delete must already be on disk.
        "held-delete" => {
            let _lock = hold(root, "index.json");
            open(root);
            let added = shelf::shelf_items().into_iter().find(|i| i.text == "added").unwrap();
            shelf::shelf_delete(added.id).unwrap();
            std::process::exit(0);
        }
        // An out-of-date second file, and the list held at the start: what index.json already took stays deleted.
        "stale-then-held" => {
            let lock = hold(root, "index.json");
            open(root);
            notes::shelf_add_note("later".into()).unwrap();
            drop(lock);
            let end = std::time::Instant::now() + Duration::from_secs(15);
            while !std::fs::read_to_string(root.join("shelf/index.json")).unwrap_or_default().contains("later") {
                assert!(std::time::Instant::now() < end, "never written");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        "read" => {
            open(root);
            std::fs::write(root.join("seen.txt"), texts().join(",")).unwrap();
        }
        _ => panic!("unknown run"),
    }
}

fn run(what: &str, root: &Path) {
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_change_is_there_at_the_next_start", "--nocapture"])
        .env(ENV, format!("{what}|{}", root.display()))
        .status()
        .unwrap();
    assert!(status.success(), "run {what}");
}

fn fresh(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("mimi-shelf-exit-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("shelf")).unwrap();
    let old = r#"{"v":1,"items":[{"id":"a-1","kind":"note","name":"old","file":"","w":0,"h":0,"bytes":0,"at":1,"text":"old"}]}"#;
    std::fs::write(root.join("shelf/index.json"), old).unwrap();
    root
}

fn seen(root: &Path) -> String {
    run("read", root);
    std::fs::read_to_string(root.join("seen.txt")).unwrap()
}

fn note(id: &str, text: &str) -> String {
    format!(r#"{{"id":"{id}","kind":"note","name":"{text}","file":"","w":0,"h":0,"bytes":0,"at":1,"text":"{text}"}}"#)
}

fn picture(id: &str, text: &str) -> String {
    format!(r#"{{"id":"{id}","kind":"shot","name":"{text}","file":"{text}.png","w":1,"h":1,"bytes":1,"at":4102444800000,"text":"{text}"}}"#)
}

/// Something else writes index.json after the second file: its time is newer, and it has none of the parked items.
fn rewrite_index(root: &Path, items: &[String]) {
    std::thread::sleep(Duration::from_millis(100));
    std::fs::write(root.join("shelf/index.json"), format!(r#"{{"v":1,"items":[{}]}}"#, items.join(","))).unwrap();
}

#[test]
fn a_change_is_there_at_the_next_start() {
    if let Ok(v) = std::env::var(ENV) {
        let (what, root) = v.split_once('|').unwrap();
        return child(what, Path::new(root));
    }
    let root = fresh("held");
    run("held", &root);
    assert_eq!(seen(&root), "added,old", "held at exit");
    assert_eq!(seen(&root), "added,old", "and it stays");
    let _ = std::fs::remove_dir_all(&root);

    let root = fresh("twice");
    run("held", &root);
    run("held-again", &root);
    assert_eq!(seen(&root), "added,added later,old", "held at two exits");
    let _ = std::fs::remove_dir_all(&root);

    let root = fresh("parked-held");
    run("held", &root);
    run("parked-held", &root);
    assert_eq!(seen(&root), "added,added later,old", "the second file was held");
    let _ = std::fs::remove_dir_all(&root);

    // The second file stays after index.json took its items: it must not undo what came later.
    let root = fresh("stale-added");
    run("held", &root);
    run("stale", &root);
    assert_eq!(seen(&root), "new,old", "a stale file of additions");
    let _ = std::fs::remove_dir_all(&root);

    let root = fresh("stale-whole");
    run("failed", &root);
    run("stale", &root);
    assert_eq!(seen(&root), "new", "a stale full list");
    let _ = std::fs::remove_dir_all(&root);

    let root = fresh("stale-held");
    run("held", &root);
    run("stale", &root);
    run("stale-then-held", &root);
    assert_eq!(seen(&root), "later,new,old", "what index.json took and lost again does not come back");
    let _ = std::fs::remove_dir_all(&root);

    // The second file is older than index.json, but index.json never had its items: they stay.
    let root = fresh("older-added");
    run("held", &root);
    rewrite_index(&root, &[note("a-1", "old")]);
    assert_eq!(seen(&root), "added,old", "an addition that index.json never had");
    let _ = std::fs::remove_dir_all(&root);

    // A picture without its file was deleted: it does not come back. One with its file does.
    let root = fresh("older-pictures");
    let parked = format!(r#"{{"whole":false,"id":"p","items":[{},{}]}}"#, picture("b-1", "kept"), picture("b-2", "gone"));
    std::fs::write(root.join("shelf/index.pending.json"), parked).unwrap();
    std::fs::write(root.join("shelf/kept.png"), "x").unwrap();
    rewrite_index(&root, &[note("a-1", "old")]);
    assert_eq!(seen(&root), "kept,old");
    let _ = std::fs::remove_dir_all(&root);

    // A full list that is older than an index.json from elsewhere: both are kept. A deleted note ("old") cannot be told
    // from a new one here, so it comes back.
    let root = fresh("older-whole");
    run("failed", &root);
    rewrite_index(&root, &[note("a-1", "old"), note("c-1", "sync")]);
    assert_eq!(seen(&root), "added,old,sync");
    let _ = std::fs::remove_dir_all(&root);

    let root = fresh("crash-after-delete");
    run("held", &root);
    run("held-delete", &root);
    assert_eq!(seen(&root), "old", "a delete while held stays without an exit save");
    let _ = std::fs::remove_dir_all(&root);

    let root = fresh("damaged-held");
    run("held", &root);
    run("damaged-held", &root);
    assert_eq!(seen(&root), "added,added later", "damaged index, second file held");
    let _ = std::fs::remove_dir_all(&root);

    let root = fresh("stuck");
    std::fs::create_dir_all(root.join("no-config/shelf")).unwrap();
    std::fs::rename(root.join("shelf/index.json"), root.join("no-config/shelf/index.json")).unwrap();
    run("stuck-1", &root);
    run("stuck-2", &root);
    assert_eq!(seen(&root), "old,stuck-1,stuck-2", "two exits with the old list stuck");
    let _ = std::fs::remove_dir_all(&root);

    let root = fresh("damaged");
    std::fs::write(root.join("shelf/index.pending.json"), "{broken").unwrap();
    assert_eq!(seen(&root), "old");
    assert_eq!(std::fs::read_to_string(root.join("shelf/index.pending.json.bak")).unwrap(), "{broken");
    let _ = std::fs::remove_dir_all(&root);

    let root = fresh("failed");
    run("failed", &root);
    assert_eq!(seen(&root), "added", "a failed write at exit: the delete stays");
    let _ = std::fs::remove_dir_all(&root);
}
