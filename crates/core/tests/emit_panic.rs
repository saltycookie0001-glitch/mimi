//! A panic in the host's callback must not stop the alarms. audio::spawn never runs, so a ring cannot change the volume.

use mimi_core::alarms::{self, cmd};
use mimi_core::events::Emit;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_panic_in_the_callback_does_not_stop_the_next_alarm() {
    let dir = temp("panic");
    let (tx, rang) = mpsc::channel();
    let first = AtomicBool::new(true);
    let emit: Emit = Arc::new(move |name, v| {
        if name == "alarm" {
            tx.send(v["alarm"]["id"].as_str().unwrap().to_string()).unwrap();
            assert!(!first.swap(false, Ordering::SeqCst), "the test panic");
        }
    });
    alarms::spawn(&dir, &emit);
    for label in ["One", "Two"] {
        let a = cmd::alarm_add(label.into(), alarms::now_ms() + 500, vec![]).unwrap();
        assert_eq!(rang.recv_timeout(Duration::from_secs(8)).expect("the alarm rang"), a.id);
        cmd::alarm_delete(a.id); // only one alarm rings at a time
    }
    let _ = std::fs::remove_dir_all(dir);
}
