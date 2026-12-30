//! A save that fails must be told to the host, and is tried again. A process of its own: the alarm store is global.

use mimi_core::alarms::{self, cmd};
use mimi_core::events::{self, Emit};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[test]
fn a_failed_save_is_reported_and_written_later() {
    let dir = std::env::temp_dir().join(format!("mimi-alarm-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // A folder where the temp file goes: every write fails.
    let blocker = dir.join("alarms.json.tmp");
    std::fs::create_dir_all(&blocker).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let emit: Emit = Arc::new(move |name, v| log.lock().unwrap().push(format!("{name} {v}")));
    alarms::spawn(&dir, &emit);

    let made = cmd::alarm_add("Far away".into(), alarms::now_ms() + 86_400_000, vec![]).unwrap();
    assert!(events::flush(Duration::from_secs(5)));
    assert!(alarms::unsaved(), "the failure is known at once");
    assert!(seen.lock().unwrap().iter().any(|e| e == r#"alarm-save {"ok":false}"#));
    assert!(!dir.join("alarms.json").exists());
    assert!(cmd::alarms_list().iter().any(|a| a.id == made.id), "the alarm still rings this session");

    std::fs::remove_dir(&blocker).unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while alarms::unsaved() {
        assert!(Instant::now() < end, "never written again");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(events::flush(Duration::from_secs(5)));
    assert!(std::fs::read_to_string(dir.join("alarms.json")).unwrap().contains("Far away"));
    assert!(seen.lock().unwrap().iter().any(|e| e == r#"alarm-save {"ok":true}"#));
    let _ = std::fs::remove_dir_all(&dir);
}
