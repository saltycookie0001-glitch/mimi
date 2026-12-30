//! A damaged grow.json that cannot be moved aside (no delete access): it is not written over, the host is told, and
//! the exit says that the Kiln is not saved.
#![cfg(windows)]

use mimi_core::events::{Emit, flush};
use std::os::windows::fs::OpenOptionsExt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn a_session_kept_only_in_memory_is_told() {
    let dir = std::env::temp_dir().join(format!("mimi-grow-stuck-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("grow.json"), "{broken").unwrap();
    // Others may read it, not rename or replace it.
    let _lock = std::fs::OpenOptions::new().read(true).share_mode(1).open(dir.join("grow.json")).unwrap();
    // A round that ended a moment ago counts at start.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    std::fs::write(dir.join("focus.json"), format!(r#"{{"end_at":{},"len_min":25,"days":[],"best":0}}"#, now - 1000)).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let emit: Emit = Arc::new(move |name, v| log.lock().unwrap().push(format!("{name} {v}")));
    mimi_core::focus::spawn(&dir, &emit);
    assert!(flush(Duration::from_secs(5)));
    assert!(seen.lock().unwrap().iter().any(|e| e == r#"grow-save {"ok":false}"#), "{:?}", seen.lock().unwrap());
    assert_eq!(mimi_core::flush_failed(Duration::from_millis(500)), ["kiln"]);
    assert_eq!(std::fs::read_to_string(dir.join("grow.json")).unwrap(), "{broken");
    let _ = std::fs::remove_dir_all(dir);
}
