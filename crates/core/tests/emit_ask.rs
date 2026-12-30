//! "ask-chunk" and "ask-end" from a fake server on this PC. No key and no Credential Manager.

use mimi_core::ask::{live, net, run};
use mimi_core::events::Emit;
use std::io::{Read, Write};
use std::sync::{Arc, mpsc};
use std::time::Duration;

#[test]
fn a_question_emits_its_chunks_and_one_end() {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let (mut s, _) = server.accept().unwrap();
        let mut request = Vec::new();
        let mut part = [0u8; 4096];
        // Read the whole request: closing with unread bytes resets the connection.
        while let Ok(n) = s.read(&mut part) {
            request.extend_from_slice(&part[..n]);
            if n == 0 || request.ends_with(b"}") {
                break;
            }
        }
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: [DONE]\n\n");
    });
    let (tx, got) = mpsc::channel();
    let emit: Emit = Arc::new(move |name, v| tx.send(format!("{name} {v}")).unwrap());
    let ep = net::parse_base(&format!("http://127.0.0.1:{port}/v1")).unwrap();
    let cancel = Arc::new(live::Cancel::default());
    let slot = run::SLOTS.take().unwrap();
    let reg = run::Reg::new("q1", cancel.clone()).unwrap();
    run::spawn(emit, "q1".into(), ep, "m".into(), None, vec![live::Msg { role: "user", text: "q".into() }], cancel, slot, reg);
    let next = || got.recv_timeout(Duration::from_secs(10)).expect("an event");
    assert_eq!(next(), r#"ask-chunk {"id":"q1","text":"Hi"}"#);
    assert_eq!(next(), r#"ask-end {"id":"q1","state":"done","text":"Hi","error":""}"#);
}
