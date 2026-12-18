//! Loopback tests: the server on 127.0.0.1 only (never 0.0.0.0, so no firewall prompt).
use super::*;
use std::io::{Read, Write};
use std::sync::mpsc;

fn tmp(tag: &str) -> PathBuf {
    let mut r = [0u8; 4];
    let _ = getrandom::fill(&mut r);
    let d = std::env::temp_dir().join(format!("mimi-beam-it-{tag}-{:02x}{:02x}{:02x}{:02x}", r[0], r[1], r[2], r[3]));
    std::fs::create_dir_all(&d).unwrap();
    d
}

type Got = std::sync::Arc<Mutex<Vec<String>>>;

fn up(cfg: Cfg) -> (Handle, Got) {
    let got: Got = Default::default();
    let g = got.clone();
    let h = start(cfg, |_| {}, move |_, n, _| g.lock().unwrap().push(n.to_string())).unwrap();
    (h, got)
}

fn recv_cfg(dir: &Path) -> Cfg {
    Cfg::new(Ipv4Addr::LOCALHOST, None, dir.to_path_buf())
}

fn send_cfg(dir: &Path, body: &[u8]) -> Cfg {
    let f = dir.join("Мой файл.txt");
    std::fs::write(&f, body).unwrap();
    Cfg::new(Ipv4Addr::LOCALHOST, Some((f, "Мой файл.txt".into(), body.len() as u64)), dir.to_path_buf())
}

/// Sends raw bytes, reads the whole answer. Returns (status code, text of head, body bytes).
fn raw(h: &Handle, req: &[u8]) -> (u16, String, Vec<u8>) {
    let mut s = TcpStream::connect(local(h)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(req).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let at = out.windows(4).position(|w| w == b"\r\n\r\n").map_or(out.len(), |p| p + 4);
    let head = String::from_utf8_lossy(&out[..at]).into_owned();
    let code = head.get(9..12).and_then(|c| c.parse().ok()).unwrap_or(0);
    (code, head, out[at..].to_vec())
}

fn get(h: &Handle, path: &str, host: &str) -> (u16, String, Vec<u8>) {
    raw(h, format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes())
}

fn tok(h: &Handle) -> String {
    h.url.rsplit('/').next().unwrap().to_string()
}

fn put(h: &Handle, name: &str, len: u64, body: &[u8]) -> (u16, String, Vec<u8>) {
    let a = h.shared.addr.clone();
    let mut r = format!("PUT /{}/up HTTP/1.1\r\nHost: {a}\r\nOrigin: http://{a}\r\nX-Name: {name}\r\nContent-Length: {len}\r\n\r\n", tok(h)).into_bytes();
    r.extend_from_slice(body);
    raw(h, &r)
}

fn wait_closed(h: &Handle) {
    for _ in 0..30 {
        if TcpStream::connect(local(h)).is_err() {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
    panic!("the listener is still open");
}

#[test]
fn wrong_token_and_bad_host() {
    let d = tmp("tok");
    let (h, _) = up(recv_cfg(&d));
    let a = h.shared.addr.clone();
    let (c, head, body) = get(&h, "/00000000000000000000000000000000/", &a);
    assert_eq!((c, body.len()), (404, 0));
    assert!(head.contains("nosniff") && head.contains("no-store") && head.contains("default-src 'none'"));
    let (c2, head2, _) = get(&h, "/", &a);
    assert_eq!(c2, 404);
    // The same answer for a short, a long and an empty token.
    assert_eq!(head.replace("Content-Type", "").len(), head2.replace("Content-Type", "").len());
    assert_eq!(get(&h, &format!("/{}", tok(&h)), "evil.test").0, 421);
    assert_eq!(get(&h, &format!("/{}", tok(&h)), "127.0.0.1:1").0, 421);
    assert_eq!(raw(&h, format!("GET /{} HTTP/1.1\r\nHost: {a}\r\nOrigin: http://evil.test\r\n\r\n", tok(&h)).as_bytes()).0, 403);
    let (c, head, page) = get(&h, &format!("/{}", tok(&h)), &a);
    assert_eq!(c, 200);
    assert!(head.contains("text/html") && String::from_utf8_lossy(&page).contains(&tok(&h)));
    assert_eq!(get(&h, &format!("/{}/a.js", tok(&h)), &a).0, 200);
    assert_eq!(get(&h, &format!("/{}/a.css", tok(&h)), &a).0, 200);
    assert_eq!(get(&h, &format!("/{}/f", tok(&h)), &a).0, 404, "receive mode has no download");
    assert!(h.status().seen);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn twenty_misses_cut_off_that_address() {
    let d = tmp("miss");
    let (h, _) = up(recv_cfg(&d));
    let a = h.shared.addr.clone();
    for _ in 0..20 {
        get(&h, "/nope", &a);
    }
    // That address is cut off (the connection closes without an answer); the session itself lives on.
    assert_eq!(get(&h, &format!("/{}", tok(&h)), &a).0, 0);
    assert_eq!(h.status().state, State::Waiting);
    let ip: IpAddr = "10.0.0.9".parse().unwrap();
    assert!(h.shared.slot(ip), "another address is not affected");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn one_address_holds_three_slots_and_the_first_valid_one_is_pinned() {
    let d = tmp("pin");
    let (h, _) = up(recv_cfg(&d));
    let (a, b): (IpAddr, IpAddr) = ("10.0.0.1".parse().unwrap(), "10.0.0.2".parse().unwrap());
    assert!(h.shared.slot(a) && h.shared.slot(a) && h.shared.slot(a));
    assert!(!h.shared.slot(a), "a fourth connection from one address");
    assert!(h.shared.slot(b));
    drop(Slot(h.shared.clone(), a));
    assert!(h.shared.slot(a), "a freed slot can be taken again");
    assert!(h.shared.admit(a) && h.shared.admit(a));
    assert!(!h.shared.admit(b), "the session is pinned to the first address");
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn download_then_the_session_ends() {
    let d = tmp("dl");
    let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let (h, _) = up(send_cfg(&d, &data));
    let a = h.shared.addr.clone();
    let (c, head, page) = get(&h, &format!("/{}", tok(&h)), &a);
    assert_eq!(c, 200);
    let page = String::from_utf8_lossy(&page);
    assert!(page.contains("Мой файл.txt") && !page.contains("{NAME}") && !page.contains("{T}"));
    assert!(head.contains("text/html"));
    assert_eq!(h.status().state, State::Waiting, "the page alone is not a download");
    let (c, head, body) = get(&h, &format!("/{}/f", tok(&h)), &a);
    assert_eq!(c, 200);
    assert!(head.contains("filename*=UTF-8''%D0%9C") && head.contains("attachment"));
    assert_eq!(body, data);
    wait_closed(&h);
    assert_eq!(h.status().state, State::Sent);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn upload_lands_in_the_folder() {
    let d = tmp("up");
    let (h, got) = up(recv_cfg(&d));
    let (c, _, _) = put(&h, "..%2F..%2Fphoto%20one.jpg", 5, b"hello");
    assert_eq!(c, 201);
    assert_eq!(std::fs::read(d.join("photo one.jpg")).unwrap(), b"hello");
    assert_eq!(put(&h, "photo%20one.jpg", 2, b"hi").0, 201);
    assert_eq!(std::fs::read(d.join("photo one (2).jpg")).unwrap(), b"hi");
    assert_eq!(put(&h, "setup.exe", 2, b"hi").0, 400, "blocked type");
    assert_eq!(put(&h, "%zz", 2, b"hi").0, 400, "bad name");
    assert_eq!(raw(&h, format!("PUT /{}/up HTTP/1.1\r\nHost: {}\r\nX-Name: a\r\n\r\n", tok(&h), h.shared.addr).as_bytes()).0, 411, "no length");
    assert_eq!(raw(&h, format!("PUT /{}/up HTTP/1.1\r\nHost: {}\r\nX-Name: a\r\nTransfer-Encoding: chunked\r\n\r\n", tok(&h), h.shared.addr).as_bytes()).0, 501);
    assert_eq!(got.lock().unwrap().clone(), ["photo one.jpg", "photo one (2).jpg"]);
    let st = h.status();
    assert_eq!((st.state, st.n), (State::Received, 2));
    let left: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(left.len(), 2, "{left:?}");
    h.stop();
    assert_eq!(h.status().state, State::Received, "Stop keeps the result");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn send_session_refuses_uploads() {
    let d = tmp("sendput");
    let (h, _) = up(send_cfg(&d, b"abc"));
    assert_eq!(put(&h, "a.txt", 1, b"x").0, 404);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn over_the_limits_is_refused_before_the_body() {
    let d = tmp("big");
    let (h, _) = up(recv_cfg(&d));
    assert_eq!(put(&h, "big.bin", 1024 * 1024 * 1024 + 1, b"").0, 413, "over 1 GB");
    assert_eq!(put(&h, "big.bin", 200 * 1024 * 1024 + 1, b"").0, 413, "over 200 MB");
    h.stop();
    // Session total: a small limit shows the sum is counted across files.
    let mut cfg = recv_cfg(&d);
    (cfg.file_max, cfg.session_max) = (600, 1000);
    let (h, _) = up(cfg);
    assert_eq!(put(&h, "a.bin", 600, &[1u8; 600]).0, 201);
    assert_eq!(put(&h, "b.bin", 600, &[1u8; 600]).0, 413, "session full");
    assert_eq!(put(&h, "c.bin", 400, &[1u8; 400]).0, 201);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn slow_clients_are_dropped() {
    let d = tmp("slow");
    let mut cfg = recv_cfg(&d);
    (cfg.head_wait, cfg.idle) = (Duration::from_millis(600), Duration::from_millis(600));
    let (h, _) = up(cfg);
    // Header never finishes.
    let mut s = TcpStream::connect(local(&h)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    s.write_all(b"GET / HTTP/1.1\r\nHost: x").unwrap();
    let t = Instant::now();
    let mut buf = [0u8; 16];
    assert_eq!(s.read(&mut buf).unwrap_or(0), 0, "closed with no answer");
    assert!(t.elapsed() < Duration::from_secs(3));
    // Body stalls after 3 of 10 bytes: no file and no .part stay.
    let mut s = TcpStream::connect(local(&h)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let a = h.shared.addr.clone();
    s.write_all(format!("PUT /{}/up HTTP/1.1\r\nHost: {a}\r\nX-Name: a.txt\r\nContent-Length: 10\r\n\r\nabc", tok(&h)).as_bytes()).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    assert!(String::from_utf8_lossy(&out).starts_with("HTTP/1.1 400"));
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
    h.stop();
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_link_ends_after_its_time() {
    let d = tmp("ttl");
    let mut cfg = recv_cfg(&d);
    cfg.ttl = Duration::from_millis(500);
    let (h, _) = up(cfg);
    wait_closed(&h);
    assert_eq!(h.status().state, State::Closed);
    let (tx, rx) = mpsc::channel();
    tx.send(h.stopped()).unwrap();
    assert!(rx.recv().unwrap());
    let _ = std::fs::remove_dir_all(&d);
}
