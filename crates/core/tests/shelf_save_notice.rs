//! A shelf list that cannot be written is told to the host once ("shelf-save"), and once when it is written again.
#![cfg(windows)]

use mimi_core::events::{Emit, flush};
use mimi_core::shelf::{self, notes};
use std::os::windows::fs::OpenOptionsExt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[test]
fn a_shelf_that_cannot_save_is_told_once() {
    let root = std::env::temp_dir().join(format!("mimi-shelf-notice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("shelf");
    std::fs::create_dir_all(&dir).unwrap();
    let index = dir.join("index.json");
    std::fs::write(&index, r#"{"v":1,"items":[]}"#).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let emit: Emit = Arc::new(move |name, v| {
        if name == "shelf-save" {
            log.lock().unwrap().push(v.to_string());
        }
    });
    let told = || {
        assert!(flush(Duration::from_secs(5)));
        seen.lock().unwrap().clone()
    };
    let wait = |want: usize| {
        let end = Instant::now() + Duration::from_secs(20);
        while told().len() < want {
            assert!(Instant::now() < end, "not told: {:?}", told());
            std::thread::sleep(Duration::from_millis(100));
        }
    };

    // Held from the start: nothing to say until there is something to lose.
    let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&index).unwrap();
    shelf::open_shelf(&root.join("no-config"), &root, &emit);
    assert!(told().is_empty(), "{:?}", told());
    notes::shelf_add_note("one".into()).unwrap();
    notes::shelf_add_note("two".into()).unwrap();
    assert_eq!(told(), [r#"{"ok":false}"#]);
    drop(lock);
    wait(2);
    assert_eq!(told(), [r#"{"ok":false}"#, r#"{"ok":true}"#]);

    // A write that fails.
    std::fs::create_dir(dir.join("index.json.tmp")).unwrap();
    notes::shelf_add_note("three".into()).unwrap();
    notes::shelf_add_note("four".into()).unwrap();
    assert_eq!(told()[2..], [r#"{"ok":false}"#]);
    std::fs::remove_dir(dir.join("index.json.tmp")).unwrap();
    wait(4);
    assert_eq!(told()[3..], [r#"{"ok":true}"#]);
    let _ = std::fs::remove_dir_all(root);
}
