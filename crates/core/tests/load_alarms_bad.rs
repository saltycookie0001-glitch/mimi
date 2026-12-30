//! alarms.json that is not UTF-8 is a damaged file: it is kept as .bak.

use mimi_core::alarms::{self, cmd};
use mimi_core::events::Emit;
use std::sync::Arc;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_file_that_is_not_utf8_is_kept_as_bak() {
    let dir = temp("alarms-bad");
    let old: &[u8] = b"{\"alarms\":[\xff";
    std::fs::write(dir.join("alarms.json"), old).unwrap();
    let emit: Emit = Arc::new(|_, _| {});
    alarms::spawn(&dir, &emit);
    cmd::alarm_add("New".into(), 4_102_444_800_000, vec![]).unwrap();
    assert_eq!(std::fs::read(dir.join("alarms.json.bak")).unwrap(), old);
    let _ = std::fs::remove_dir_all(dir);
}
