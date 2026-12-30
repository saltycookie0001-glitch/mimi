use mimi_core::events::Emit;
use mimi_core::focus;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A session that ends two seconds after the start, in a temp folder.
#[test]
fn a_finished_session_emits_grow_update_and_focus_done() {
    let dir = std::env::temp_dir().join(format!("mimi-focus-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let end = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() + 2000;
    std::fs::write(dir.join("focus.json"), format!(r#"{{"end_at":{end},"len_min":25,"days":[],"best":0}}"#)).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let emit: Emit = Arc::new(move |name, v| log.lock().unwrap().push(format!("{name} {v}")));
    focus::spawn(&dir, &emit);
    for _ in 0..80 {
        if seen.lock().unwrap().len() == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        *seen.lock().unwrap(),
        [
            r#"grow-update {"sessions":1,"welcome":false,"worn":{"hat":null,"glaze":null,"tint":null,"mood":null},"seen":[],"new_piece":"beret"}"#,
            r#"focus-done {"end_at":null,"len_min":25,"stars_today":1,"streak":1,"best":1,"crown":false,"unseen":false}"#,
        ]
    );
    let _ = std::fs::remove_dir_all(dir);
}
