//! "Join" opens only the checked link of a known meeting. Its own process: other tests replace the meeting list.

use mimi_core::calendar::CalEvent;
use mimi_core::host::{Open, Opener};
use mimi_core::meeting;
use std::sync::{Arc, Mutex};

#[test]
fn join_opens_only_the_checked_link_of_a_known_meeting() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let w = asked.clone();
    let open: Opener = Arc::new(move |what| {
        w.lock().unwrap().push(what);
        Ok(())
    });
    let ev = |id: &str, link: &str| CalEvent { id: id.into(), title: "m".into(), at: 0, link: link.into() };
    meeting::remember(&[ev("join-ok", "https://meet.google.com/abc-defg-hij"), ev("join-bad", "file:///C:/x.exe")]);
    for id in ["join-bad", "join-unknown"] {
        assert_eq!(meeting::meeting_join(&open, id.into()), Err("This meeting has no link.".into()));
    }
    assert!(asked.lock().unwrap().is_empty());
    meeting::meeting_join(&open, "join-ok".into()).unwrap();
    assert_eq!(*asked.lock().unwrap(), [Open::Url("https://meet.google.com/abc-defg-hij".into())]);
}
