use mimi_core::alarms::{self, cmd};
use mimi_core::events::Emit;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A temp folder and a 1 s timer. audio::spawn never runs, so the ring cannot change the volume.
#[test]
fn a_ring_emits_alarms_and_alarm() {
    let dir = std::env::temp_dir().join(format!("mimi-alarms-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let emit: Emit = Arc::new(move |name, v| log.lock().unwrap().push((name.to_string(), v.to_string())));
    alarms::spawn(&dir, &emit);
    let a = cmd::alarm_add("Tea".into(), alarms::now_ms() + 500, vec![]).unwrap();
    let ring = || seen.lock().unwrap().iter().find(|e| e.0 == "alarm").cloned();
    for _ in 0..50 {
        if ring().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let flush = || assert!(mimi_core::events::flush(Duration::from_secs(10)));
    flush();
    let (id, at) = (&a.id, a.at);
    // "alarms" is a struct list (field order); "alarm" is a json! value in the app (sorted keys).
    let first =
        format!(r#"[{{"id":"{id}","label":"Tea","at":{at},"days":[],"source":"manual","stage":2,"planned":null,"link":"","joined":false,"off":false,"gcal":false,"gcal_id":null,"ring_at":null}}]"#);
    assert_eq!(seen.lock().unwrap()[0], ("alarms".to_string(), first));
    let got = ring().expect("the alarm rang").1;
    let rang = alarms_ring_at(&got);
    assert_eq!(
        got,
        format!(
            r#"{{"alarm":{{"at":{at},"days":[],"gcal":false,"gcal_id":null,"id":"{id}","joined":false,"label":"Tea","link":"","off":false,"planned":null,"ring_at":{rang},"source":"manual","stage":3}},"stage":"ring"}}"#
        )
    );
    cmd::alarm_delete(a.id.clone());
    flush();
    assert_eq!(seen.lock().unwrap().last().unwrap(), &("alarms".to_string(), "[]".to_string()));
    let _ = std::fs::remove_dir_all(dir);
}

fn alarms_ring_at(json: &str) -> i64 {
    serde_json::from_str::<serde_json::Value>(json).unwrap()["alarm"]["ring_at"].as_i64().unwrap()
}
