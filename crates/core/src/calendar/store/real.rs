//! Real-world check of the Calendar Link code (ignored by default). Run with MIMI_REAL_CAL=1 and --ignored --nocapture.
//! It reads the real calendar.json read-only, works only in a temp dir, and uses test-only credential targets.
//! It never prints the address.

use super::*;
use crate::ask::cred;
use crate::calendar::{feed, ical, link};

const T1: &str = "mimi.calendar.test000000000";
const T2: &str = "mimi.calendar.test000000001";

fn cleanup() {
    let _ = cred::clear_at(T1);
    let _ = cred::clear_at(T2);
}

#[test]
#[ignore]
fn real_calendar_link() {
    if std::env::var("MIMI_REAL_CAL").as_deref() != Ok("1") {
        return;
    }
    cleanup();
    let real = PathBuf::from(std::env::var("APPDATA").unwrap()).join("com.mimi.island").join("calendar.json");
    let text = std::fs::read_to_string(&real).expect("read real calendar.json"); // read only
    let cfg: Config = serde_json::from_str(&text).expect("parse real calendar.json");
    let url = cfg.ical_url.clone();
    println!("real file: legacy ical_url present = {}, calendars entries = {}", !url.is_empty(), cfg.calendars.len());
    assert!(!url.is_empty(), "no legacy address in the real file");

    // 2. parse / provider
    let l = link::parse(&url).unwrap_or_else(|_| panic!("link::parse refused the address"));
    let host = reqwest::Url::parse(&l.url).unwrap().host_str().unwrap_or("").to_string();
    println!("2. provider={} host={} same_as_input={}", l.provider.key(), host, l.url == url);

    // 3. fetch with the new path
    let http = feed::client(20);
    let t0 = std::time::Instant::now();
    let body = feed::fetch(&http, &l.url).unwrap_or_else(|e| panic!("fetch failed: {e}"));
    let ms = t0.elapsed().as_millis();
    let mut ev = ical::upcoming(&body);
    ev.sort_by_key(|e| e.at);
    println!("3. fetch_ms={ms} bytes={} vevents_in_feed={} events(-1h..+2d)={}", body.len(), body.matches("BEGIN:VEVENT").count(), ev.len());
    for e in ev.iter().take(3) {
        let t = chrono::DateTime::from_timestamp_millis(e.at).unwrap().with_timezone(&chrono::Local);
        println!("   next: {} | {}", t.format("%Y-%m-%d %H:%M"), e.title);
    }

    // 4. credential round trip, test target only. Under cfg(test) the store is in memory (ask/cred_fake.rs): this step
    // proves nothing about the Windows Credential Manager.
    cred::set_at(T1, &url, MAX_LEN).expect("save test credential");
    let back = cred::get_at(T1, MAX_LEN);
    println!("4. roundtrip_equal={}", back.as_deref() == Some(url.as_str()));
    cred::clear_at(T1).expect("clear test credential");
    println!("4. gone_after_delete={}", cred::get_at(T1, MAX_LEN).is_none());

    // 5. migration on a copy in a temp dir, test credential target through the saver closure
    let dir = std::env::temp_dir().join(format!("mimi-real-cal-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("calendar.json"), &text).unwrap();
    init(dir.clone()); // test-only: this process uses the temp dir
    let mut saved_id = String::new();
    update(|c| {
        let mut saver = |id: &str, u: &str| {
            saved_id = id.to_string();
            cred::set_at(T2, u, MAX_LEN)
        };
        println!("5. migrate_changed={}", migrate(c, &mut saver));
        Ok(())
    })
    .expect("update");
    let after = std::fs::read_to_string(dir.join("calendar.json")).unwrap();
    let c2 = load();
    println!(
        "5. temp_file_has_url={} temp_has_ical_url_key={} entries={} provider={} id_ok={} cred_equal={}",
        after.contains(&url),
        after.contains("ical_url"),
        c2.calendars.len(),
        c2.calendars.first().map(|e| e.provider.as_str()).unwrap_or(""),
        id_ok(&saved_id),
        cred::get_at(T2, MAX_LEN).as_deref() == Some(url.as_str())
    );
    cred::clear_at(T2).expect("clear test credential 2");
    println!("5. cred_gone_after_delete={}", cred::get_at(T2, MAX_LEN).is_none());

    // 6. offline: cache in the temp dir, a failing fetch, events come from the cache
    if ev.is_empty() {
        // the feed has nothing in the window: use one fake event so the cache path is really checked
        ev.push(CalEvent { id: "cal:fake:1".into(), title: "Fake cached meeting".into(), at: 1, link: String::new() });
    }
    let mut cache = Cache::new();
    cache.insert(saved_id.clone(), ev.clone());
    save_cache(&cache);
    let loaded = load_cache().expect("the cache can be read");
    let fail = feed::fetch(&http, "https://calendar-offline-test.invalid/a.ics");
    let used = match fail {
        Ok(_) => None,
        Err(msg) => {
            println!("6. fetch_error=\"{msg}\"");
            loaded.get(&saved_id).cloned()
        }
    };
    println!("6. events_from_cache={} same_as_online={}", used.as_ref().map(|v| v.len()).unwrap_or(0), used.as_ref() == Some(&ev));
    let _ = std::fs::remove_dir_all(&dir);
    cleanup();
}
