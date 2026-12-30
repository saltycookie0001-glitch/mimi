use mimi_core::events::Emit;
use mimi_core::lang;
use std::sync::{Arc, Mutex};

#[test]
fn lang_set_saves_the_choice_and_emits_lang_changed() {
    let dir = std::env::temp_dir().join(format!("mimi-lang-{}", std::process::id()));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let emit: Emit = Arc::new(move |name, v| log.lock().unwrap().push(format!("{name} {v}")));
    lang::lang_set(&dir, &emit, "ru".into());
    lang::lang_set(&dir, &emit, "ru".into()); // no change, no event
    assert!(mimi_core::events::flush(std::time::Duration::from_secs(10)));
    assert_eq!(*seen.lock().unwrap(), ["lang-changed null"]);
    assert_eq!(std::fs::read_to_string(dir.join("lang")).unwrap(), "ru");
    lang::lang_set(&dir, &emit, "az".into());
    lang::load(&dir);
    assert_eq!(lang::code(), "az", "city search uses the saved language");
    let _ = std::fs::remove_dir_all(dir);
}
