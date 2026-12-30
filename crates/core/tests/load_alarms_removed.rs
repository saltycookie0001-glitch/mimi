//! alarms.json is held while a calendar is removed: its alarm does not come back after the release.
#![cfg(windows)]

use mimi_core::alarms::{self, cmd};
use mimi_core::calendar::CalEvent;
use mimi_core::events::Emit;
use std::os::windows::fs::OpenOptionsExt;
use std::sync::Arc;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hold(p: &std::path::Path, share: u32) -> std::fs::File {
    std::fs::OpenOptions::new().read(true).share_mode(share).open(p).unwrap()
}

fn emit() -> Emit {
    Arc::new(|_, _| {})
}

#[test]
fn a_removed_meeting_stays_gone() {
    let dir = temp("load-alarms-removed");
    let at = alarms::now_ms() + 3_600_000;
    let p = dir.join("alarms.json");
    let one = |id: &str, more: &str| format!(r#"{{"id":"{id}","label":"{id}","at":{at},"source":"calendar"{more}}}"#);
    let list = [one("cal:x:1", ""), one("cal:snoozed:1", &format!(r#","planned":{at}"#))];
    std::fs::write(&p, format!(r#"{{"alarms":[{}]}}"#, list.join(","))).unwrap();
    let lock = hold(&p, 0);
    alarms::spawn(&dir, &emit());
    alarms::remove_events(&["cal:x:1".to_string()]);
    alarms::set_calendar_partial(vec![]);
    drop(lock);
    // The clock reads the file again within a second.
    for _ in 0..50 {
        if cmd::alarms_list().iter().any(|a| a.id == "cal:snoozed:1") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let ids: Vec<String> = cmd::alarms_list().into_iter().map(|a| a.id).collect();
    assert!(ids.iter().any(|i| i == "cal:snoozed:1"), "a snoozed one is kept: {ids:?}");
    assert!(!ids.iter().any(|i| i == "cal:x:1"), "{ids:?}");
    // Connected again: it is not remembered as dismissed.
    alarms::set_calendar_partial(vec![CalEvent { id: "cal:x:1".into(), title: "again".into(), at, link: String::new() }]);
    assert!(cmd::alarms_list().iter().any(|a| a.id == "cal:x:1"));
    let _ = std::fs::remove_dir_all(dir);
}
