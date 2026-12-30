//! A damaged alarms.json is kept aside and said. A process of its own: the alarm store is global.

use mimi_core::alarms;
use mimi_core::events::{self, Emit};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn a_damaged_file_is_kept_and_reported() {
    let dir = std::env::temp_dir().join(format!("mimi-alarm-damaged-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("alarms.json"), r#"{"alarms":[{"id":"#).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let emit: Emit = Arc::new(move |name, v| log.lock().unwrap().push(format!("{name} {v}")));
    alarms::spawn(&dir, &emit);
    assert!(events::flush(Duration::from_secs(5)));
    assert!(alarms::damaged());
    assert!(seen.lock().unwrap().iter().any(|e| e.starts_with("alarm-damaged ")));
    assert_eq!(std::fs::read_to_string(dir.join("alarms.json.bak")).unwrap(), r#"{"alarms":[{"id":"#);
    assert!(alarms::cmd::alarms_list().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
