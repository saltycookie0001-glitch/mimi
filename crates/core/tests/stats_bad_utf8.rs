//! A stats.json that is not UTF-8 is damaged content: kept as stats.bak, and the stats are saved again.
use std::time::Duration;

#[test]
fn bytes_that_are_not_text_are_set_aside() {
    let dir = std::env::temp_dir().join(format!("mimi-stats-utf8-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let bytes = [0xFF, 0xFE, b'{', 0x80];
    std::fs::write(dir.join("stats.json"), bytes).unwrap();
    mimi_core::stats::spawn(&dir);
    mimi_core::stats::stats_ack("greet".into());
    assert!(mimi_core::flush_data(Duration::from_secs(2)));
    assert_eq!(std::fs::read(dir.join("stats.bak")).unwrap(), bytes);
    assert!(std::fs::read_to_string(dir.join("stats.json")).unwrap().contains("last_greet"));
    let _ = std::fs::remove_dir_all(dir);
}
