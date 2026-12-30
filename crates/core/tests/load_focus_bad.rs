//! focus.json that cannot be loaded is kept as .bak before the next save.

use mimi_core::events::Emit;
use mimi_core::focus;
use std::sync::Arc;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_damaged_focus_file_is_kept_as_bak() {
    let dir = temp("focus-bad");
    let old: &[u8] = b"{\"days\":[\xff";
    std::fs::write(dir.join("focus.json"), old).unwrap();
    let emit: Emit = Arc::new(|_, _| {});
    focus::spawn(&dir, &emit);
    focus::focus_start(1).unwrap();
    assert_eq!(std::fs::read(dir.join("focus.json.bak")).unwrap(), old);
    let _ = std::fs::remove_dir_all(dir);
}
