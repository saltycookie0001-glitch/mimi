//! An alarm that cannot be written still rings, from memory.
use mimi_core::alarms::{self, cmd};
use mimi_core::events::Emit;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[test]
fn an_unsaved_alarm_rings() {
    let dir = std::env::temp_dir().join(format!("mimi-alarm-ring-unsaved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("alarms.json.tmp")).unwrap(); // every write fails
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let emit: Emit = Arc::new(move |name, v| log.lock().unwrap().push(format!("{name} {v}")));
    alarms::spawn(&dir, &emit);
    let made = cmd::alarm_add("Now".into(), alarms::now_ms() + 1500, vec![]).unwrap();
    assert!(alarms::unsaved());
    let end = Instant::now() + Duration::from_secs(10);
    while !seen.lock().unwrap().iter().any(|e| e.starts_with("alarm ") && e.contains(r#""stage":"ring""#) && e.contains(&made.id)) {
        assert!(Instant::now() < end, "no ring: {:?}", seen.lock().unwrap());
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = std::fs::remove_dir_all(dir);
}
