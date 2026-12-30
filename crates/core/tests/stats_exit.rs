//! The seconds counted since the last timed save are written at exit. Debug builds only (the MIMI_STATS_TEST hook
//! counts a song every second, with no sound).
#![cfg(debug_assertions)]

use std::time::Duration;

#[test]
fn the_exit_writes_the_counted_seconds() {
    let dir = std::env::temp_dir().join(format!("mimi-stats-exit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // SAFETY: the only test of this process; no other thread runs yet.
    unsafe { std::env::set_var("MIMI_STATS_TEST", "Title|Artist") };
    mimi_core::stats::spawn(&dir);
    std::thread::sleep(Duration::from_millis(4500));
    let counted = mimi_core::stats::stats_today();
    assert!(counted >= 3, "{counted}");
    assert!(mimi_core::flush_data(Duration::from_secs(2)));
    let text = std::fs::read_to_string(dir.join("stats.json")).unwrap();
    let saved = serde_json::from_str::<serde_json::Value>(&text).unwrap()["today"]["total"].as_u64().unwrap();
    assert!(saved >= counted, "saved {saved} of {counted}");
    let _ = std::fs::remove_dir_all(dir);
}
