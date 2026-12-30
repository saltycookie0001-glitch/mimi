//! The callback may call the core: no core lock is held while it runs.

use mimi_core::alarms::{self, cmd};
use mimi_core::events::Emit;
use std::sync::{Arc, mpsc};
use std::time::Duration;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_callback_may_call_the_core() {
    let dir = temp("reentrant");
    let (tx, called) = mpsc::channel();
    let emit: Emit = Arc::new(move |name, _| {
        if name == "alarm" || name == "alarms" {
            let n = cmd::alarms_list().len();
            let _ = tx.send((name.to_string(), n));
        }
    });
    alarms::spawn(&dir, &emit);
    let (done, added) = mpsc::channel();
    std::thread::spawn(move || done.send(cmd::alarm_add("Tea".into(), alarms::now_ms() + 500, vec![]).is_ok()));
    assert_eq!(added.recv_timeout(Duration::from_secs(5)), Ok(true), "alarm_add returned");
    let next = || called.recv_timeout(Duration::from_secs(8)).expect("the callback returned from alarms_list");
    assert_eq!(next(), ("alarms".to_string(), 1));
    while next().0 != "alarm" {}
    let _ = std::fs::remove_dir_all(dir);
}
