//! A link edited into alarms.json passes the same allow list as a calendar link.

use mimi_core::events::Emit;
use std::sync::Arc;

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn an_edited_alarms_file_gives_no_bad_link() {
    let dir = temp("link");
    let alarm = |id: &str, link: &str| format!(r#"{{"id":"{id}","label":"M","at":4102444800000,"source":"calendar","link":"{link}"}}"#);
    let ok = "https://meet.google.com/abc-defg-hij";
    std::fs::write(dir.join("alarms.json"), format!(r#"{{"alarms":[{},{}]}}"#, alarm("bad", "file:///C:/x.exe"), alarm("good", ok))).unwrap();
    let emit: Emit = Arc::new(|_, _| {});
    mimi_core::alarms::spawn(&dir, &emit);
    assert_eq!(mimi_core::meeting::link_for("good").as_deref(), Some(ok));
    assert_eq!(mimi_core::meeting::link_for("bad"), None);
    let _ = std::fs::remove_dir_all(dir);
}
