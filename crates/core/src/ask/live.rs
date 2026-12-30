//! Ask Mimi: one live answer. The request runs on the async client (net.rs client_async: https, pinned public addresses, no redirects,
//! the key only in the header) and every wait is cancellable: Stop, Esc and closing the panel call Cancel::cancel, the waiting future
//! is dropped at once, the answer body is dropped, and the socket closes, even when the server says nothing.
//! No lock is held while text is passed on (the emit closure) or while waiting for the network.

use super::net::{self, Endpoint, SYSTEM};
use super::sse::{Cleaner, Decoder, Ev};
use reqwest::header::AUTHORIZATION;
use std::future::Future;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Poll, Waker};

/// A Stop button for one request. Any thread may call cancel(); the waiting future wakes at once.
#[derive(Default)]
pub struct Cancel {
    flag: AtomicBool,
    waker: Mutex<Option<Waker>>,
}

impl Cancel {
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
        let w = self.waker.lock().unwrap_or_else(|e| e.into_inner()).take(); // the guard ends with this statement: wake() runs without a lock
        if let Some(w) = w {
            w.wake();
        }
    }

    /// Waits for `f`, or returns None as soon as cancel() was called (and `f` is dropped).
    pub async fn run<F: Future>(&self, f: F) -> Option<F::Output> {
        let mut f = Box::pin(f);
        std::future::poll_fn(move |cx| {
            if self.flag.load(Ordering::SeqCst) {
                return Poll::Ready(None);
            }
            *self.waker.lock().unwrap_or_else(|e| e.into_inner()) = Some(cx.waker().clone());
            match f.as_mut().poll(cx) {
                Poll::Ready(v) => Poll::Ready(Some(v)),
                Poll::Pending if self.flag.load(Ordering::SeqCst) => Poll::Ready(None), // cancel() came between the check and the waker
                Poll::Pending => Poll::Pending,
            }
        })
        .await
    }
}

/// What a wait with a time limit ended with.
#[derive(Debug, PartialEq)]
pub enum Limited<T> {
    Done(T),
    Stopped,
    TimedOut,
}

/// Waits for `f` at most `ms` milliseconds; a Stop ends it at once. The timer is one short-lived thread that ends when the wait ends.
pub async fn limited<F: Future>(cancel: &Cancel, ms: u64, f: F) -> Limited<F::Output> {
    let late = std::sync::Arc::new(Cancel::default());
    let (stop, rx) = std::sync::mpsc::channel::<()>();
    let l2 = late.clone();
    std::thread::spawn(move || {
        if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(std::time::Duration::from_millis(ms)) {
            l2.cancel(); // the wait is over: no `stop` came
        }
    });
    let r = cancel.run(late.run(f)).await;
    drop(stop); // the timer thread ends now
    match r {
        None => Limited::Stopped,
        Some(None) => Limited::TimedOut,
        Some(Some(v)) => Limited::Done(v),
    }
}

pub struct Msg {
    pub role: &'static str,
    pub text: String,
}

/// The text is what was kept so far (cleaned, at most 800 letters). Failed carries the short owner message.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Done(String),
    Stopped(String),
    Failed(String, String),
}

const DNS_MS: u64 = 10_000;
const DOWN: &str = "Ask Mimi is not available right now.";

/// One question with the earlier turns (already checked, run.rs). emit gets each cleaned piece of the answer. The error text is for the owner:
/// short, and it never holds the address, the key or the question.
pub async fn stream_chat(ep: &Endpoint, model: &str, key: Option<&str>, msgs: &[Msg], cancel: &Cancel, mut emit: impl FnMut(&str)) -> Outcome {
    let failed = |t: &str, m: &str| Outcome::Failed(t.to_string(), m.to_string());
    let epc = ep.clone();
    // DNS is a blocking call: it waits on its own thread, a Stop does not wait for it, and it gets at most DNS_MS (then the slot is freed).
    let c = match limited(cancel, DNS_MS, crate::async_runtime::spawn_blocking(move || net::client_async(&epc))).await {
        Limited::Stopped => return Outcome::Stopped(String::new()),
        Limited::Done(Ok(Ok(c))) => c,
        Limited::Done(_) | Limited::TimedOut => return failed("", DOWN),
    };
    let mut messages = vec![serde_json::json!({"role": "system", "content": SYSTEM})];
    messages.extend(msgs.iter().map(|m| serde_json::json!({"role": m.role, "content": m.text})));
    let body = serde_json::json!({ "model": model, "messages": messages, "max_tokens": 300, "temperature": 0.5, "stream": true });
    let mut rb = c.post(format!("{}/chat/completions", ep.base)).json(&body);
    if let Some(v) = net::bearer(key) {
        rb = rb.header(AUTHORIZATION, v);
    }
    let mut resp = match cancel.run(rb.send()).await {
        None => return Outcome::Stopped(String::new()),
        Some(Err(_)) => return failed("", DOWN),
        Some(Ok(r)) => r,
    };
    match resp.status().as_u16() {
        200..=299 => {}
        401 | 403 => return failed("", "The key was refused. Check it in Settings."),
        429 => return failed("", "Too many questions. Try again soon."),
        _ => return failed("", DOWN),
    }
    let (mut dec, mut clean) = (Decoder::new(), Cleaner::default());
    loop {
        let evs = match cancel.run(resp.chunk()).await {
            None => return Outcome::Stopped(clean.text()),
            Some(Err(_)) => return failed(&clean.text(), DOWN),
            Some(Ok(Some(b))) => dec.push(&b),
            Some(Ok(None)) => {
                let mut e = dec.finish();
                e.push(Ev::Done);
                e
            }
        };
        for ev in evs {
            match ev {
                Ev::Text(t) => {
                    let piece = clean.push(&t);
                    if !piece.is_empty() {
                        emit(&piece);
                    }
                    if clean.full() {
                        return Outcome::Done(clean.text()); // the cap: the rest is not wanted, so the body is dropped here
                    }
                }
                Ev::Done => {
                    let t = clean.text();
                    return if t.is_empty() { failed("", DOWN) } else { Outcome::Done(t) };
                }
                Ev::Fail => return failed(&clean.text(), DOWN),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    enum Step {
        Send(String),
        Wait(u64),
        /// Say nothing more and wait for the client to close the connection (up to 5 s).
        Hold,
    }
    struct Seen {
        request: String,
        /// When the client closed the connection during the Hold (None: it did not).
        closed_at: Option<Instant>,
    }
    fn serve(steps: Vec<Step>) -> (u16, std::thread::JoinHandle<Seen>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = vec![0u8; 16384];
            let mut got = 0;
            while let Ok(n) = s.read(&mut buf[got..]) {
                got += n;
                let t = String::from_utf8_lossy(&buf[..got]).to_string();
                if let Some((head, body)) = t.split_once("\r\n\r\n") {
                    let len = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok())).unwrap_or(0);
                    if body.len() >= len {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let mut closed_at = None;
            for st in steps {
                match st {
                    Step::Send(t) => {
                        let _ = s.write_all(t.as_bytes());
                    }
                    Step::Wait(ms) => std::thread::sleep(Duration::from_millis(ms)),
                    Step::Hold => {
                        let t0 = Instant::now();
                        let mut b = [0u8; 64];
                        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                        if matches!(s.read(&mut b), Ok(0) | Err(_)) && t0.elapsed() < Duration::from_secs(5) {
                            closed_at = Some(Instant::now());
                        }
                    }
                }
            }
            Seen { request: String::from_utf8_lossy(&buf[..got]).to_string(), closed_at }
        });
        (port, h)
    }
    const SSE: &str = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
    fn ev(t: &str) -> Step {
        Step::Send(format!("data: {}\n\n", serde_json::json!({"choices":[{"delta":{"content":t}}]})))
    }
    fn http(status: &str, extra: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }
    fn ep(port: u16) -> Endpoint {
        net::parse_base(&format!("http://127.0.0.1:{port}/v1")).unwrap()
    }
    fn user(t: &str) -> Vec<Msg> {
        vec![Msg { role: "user", text: t.into() }]
    }
    fn ask(port: u16, key: Option<&str>, msgs: &[Msg], cancel: &Cancel) -> (Outcome, String) {
        let mut seen = String::new();
        let o = crate::async_runtime::block_on(stream_chat(&ep(port), "m1", key, msgs, cancel, |p| seen.push_str(p)));
        (o, seen)
    }

    #[test]
    fn the_answer_streams_and_the_key_goes_only_in_the_header() {
        let (port, srv) = serve(vec![Step::Send(SSE.into()), ev("Hi"), ev(" th"), Step::Wait(30), ev("ere!"), Step::Send("data: [DONE]\n\n".into())]);
        let msgs = vec![Msg { role: "user", text: "Say hi".into() }, Msg { role: "assistant", text: "Hello.".into() }, Msg { role: "user", text: "Again".into() }];
        let (o, seen) = ask(port, Some("sk-test-123"), &msgs, &Cancel::default());
        assert_eq!(o, Outcome::Done("Hi there!".into()));
        assert_eq!(seen, "Hi there!");
        let req = srv.join().unwrap().request.to_ascii_lowercase();
        assert!(req.starts_with("post /v1/chat/completions"), "{req}");
        assert!(req.contains("authorization: bearer sk-test-123"));
        assert!(req.contains(r#""model":"m1""#) && req.contains(r#""stream":true"#));
        let body: serde_json::Value = serde_json::from_str(req.split_once("\r\n\r\n").unwrap().1).unwrap();
        let roles: Vec<&str> = body["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "user"], "the system text is first and comes from Rust");
        assert!(req.contains("user-agent: mimi/"));
        assert_eq!(req.matches("sk-test-123").count(), 1, "the key is in the header only");
    }

    #[test]
    fn no_key_means_no_header() {
        let (port, srv) = serve(vec![Step::Send(SSE.into()), ev("ok"), Step::Send("data: [DONE]\n\n".into())]);
        assert_eq!(ask(port, None, &user("q"), &Cancel::default()).0, Outcome::Done("ok".into()));
        assert!(!srv.join().unwrap().request.to_ascii_lowercase().contains("authorization"));
    }

    #[test]
    fn a_redirect_is_not_followed_and_errors_are_short() {
        let (port, srv) = serve(vec![Step::Send(http("302 Found", "Location: http://127.0.0.1:9/steal\r\n", ""))]);
        let (o, _) = ask(port, Some("sk-secret-key"), &user("my private question"), &Cancel::default());
        let Outcome::Failed(t, e) = o else { panic!("{o:?}") };
        assert_eq!((t.as_str(), e.as_str()), ("", "Ask Mimi is not available right now."));
        assert!(!e.contains("secret") && !e.contains("127.0.0.1") && !e.contains("private"));
        srv.join().unwrap();
        for (status, want) in [("401 Unauthorized", "The key was refused. Check it in Settings."), ("429 Too Many Requests", "Too many questions. Try again soon."), ("500 Oops", DOWN)] {
            let (port, srv) = serve(vec![Step::Send(http(status, "", "{}"))]);
            assert_eq!(ask(port, Some("k"), &user("q"), &Cancel::default()).0, Outcome::Failed(String::new(), want.into()));
            srv.join().unwrap();
        }
    }

    #[test]
    fn an_oversized_body_is_refused() {
        let (port, srv) = serve(vec![Step::Send(http("200 OK", "", &"x".repeat(70_000)))]);
        assert!(matches!(ask(port, None, &user("q"), &Cancel::default()).0, Outcome::Failed(..)), "a line with no end");
        srv.join().unwrap();
        let (port, srv) = serve(vec![Step::Send(http("200 OK", "Content-Type: application/json\r\n", &format!("{{\"a\":\"{}\"}}", "x".repeat(70_000))))]);
        assert!(matches!(ask(port, None, &user("q"), &Cancel::default()).0, Outcome::Failed(..)), "a JSON body over 64 KB");
        srv.join().unwrap();
    }

    #[test]
    fn a_server_that_ignores_streaming_is_read_as_one_json_body() {
        let (port, srv) = serve(vec![Step::Send(http("200 OK", "Content-Type: application/json\r\n", r#"{"choices":[{"message":{"content":"Whole answer."}}]}"#))]);
        let (o, seen) = ask(port, None, &user("q"), &Cancel::default());
        assert_eq!((o, seen.as_str()), (Outcome::Done("Whole answer.".into()), "Whole answer."));
        srv.join().unwrap();
        let (port, srv) = serve(vec![Step::Send(http("200 OK", "Content-Type: application/json\r\n", r#"{"error":{"message":"no"}}"#))]);
        assert!(matches!(ask(port, None, &user("q"), &Cancel::default()).0, Outcome::Failed(..)));
        srv.join().unwrap();
    }

    #[test]
    fn an_error_in_mid_stream_keeps_the_text_so_far() {
        let (port, srv) = serve(vec![Step::Send(SSE.into()), ev("Half an "), ev("answer"), Step::Send("data: {\"error\":{\"message\":\"overloaded\"}}\n\n".into()), ev("never")]);
        assert_eq!(ask(port, None, &user("q"), &Cancel::default()).0, Outcome::Failed("Half an answer".into(), DOWN.into()));
        srv.join().unwrap();
        // the connection ends without [DONE]: the text is the answer
        let (port, srv) = serve(vec![Step::Send(SSE.into()), ev("Cut off")]);
        assert_eq!(ask(port, None, &user("q"), &Cancel::default()).0, Outcome::Done("Cut off".into()));
        srv.join().unwrap();
        // the connection ends with no text at all
        let (port, srv) = serve(vec![Step::Send(SSE.into())]);
        assert_eq!(ask(port, None, &user("q"), &Cancel::default()).0, Outcome::Failed(String::new(), DOWN.into()));
        srv.join().unwrap();
    }

    /// Cancels after `ms`; returns when it did, so the test can time the end of the request.
    fn cancel_after(c: &Arc<Cancel>, ms: u64) -> std::thread::JoinHandle<Instant> {
        let c = c.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            let t = Instant::now();
            c.cancel();
            t
        })
    }

    #[test]
    fn stop_ends_the_request_in_a_second_when_the_server_goes_silent() {
        let (port, srv) = serve(vec![Step::Send(SSE.into()), ev("Hel"), ev("lo"), Step::Hold]);
        let c = Arc::new(Cancel::default());
        // The timer starts when the whole text is here: a slow machine must not cancel before it.
        let (mut at, mut seen) = (None, String::new());
        let o = crate::async_runtime::block_on(stream_chat(&ep(port), "m1", None, &user("q"), &c, |p| {
            seen.push_str(p);
            if seen == "Hello" {
                at = Some(cancel_after(&c, 400));
            }
        }));
        let ended = Instant::now();
        let cancelled_at = at.expect("the text arrived").join().unwrap();
        assert_eq!(o, Outcome::Stopped("Hello".into()), "Stop keeps the text so far");
        assert_eq!(seen, "Hello");
        assert!(ended - cancelled_at < Duration::from_millis(500), "the call returned {:?} after Stop", ended - cancelled_at);
        let closed = srv.join().unwrap().closed_at.expect("the connection was closed").saturating_duration_since(cancelled_at);
        assert!(closed < Duration::from_secs(1), "the server saw the close {closed:?} after Stop");
    }

    #[test]
    fn stop_works_before_the_server_answers_at_all() {
        let (port, srv) = serve(vec![Step::Hold]); // reads the question, never replies
        let c = Arc::new(Cancel::default());
        let at = cancel_after(&c, 300);
        let (o, _) = ask(port, None, &user("q"), &c);
        let ended = Instant::now();
        let cancelled_at = at.join().unwrap();
        assert_eq!(o, Outcome::Stopped(String::new()));
        assert!(ended - cancelled_at < Duration::from_millis(500));
        assert!(srv.join().unwrap().closed_at.expect("closed").saturating_duration_since(cancelled_at) < Duration::from_secs(1));
    }

    #[test]
    fn a_stop_before_the_start_sends_nothing_and_a_stop_after_the_end_changes_nothing() {
        let c = Cancel::default();
        c.cancel();
        let (port, srv) = serve(vec![]);
        assert_eq!(ask(port, None, &user("q"), &c).0, Outcome::Stopped(String::new()));
        // the server thread still waits for a client (none came: the stop was first): connect once so it can end
        let _ = std::net::TcpStream::connect(("127.0.0.1", port));
        srv.join().unwrap();
        let (port, srv) = serve(vec![Step::Send(SSE.into()), ev("ok"), Step::Send("data: [DONE]\n\n".into())]);
        let c = Cancel::default();
        assert_eq!(ask(port, None, &user("q"), &c).0, Outcome::Done("ok".into()));
        c.cancel();
        srv.join().unwrap();
    }

    #[test]
    fn the_800_letter_cap_ends_the_request() {
        let (port, srv) = serve(vec![Step::Send(SSE.into()), ev(&"a".repeat(500)), ev(&"b".repeat(500)), Step::Hold]);
        let t0 = Instant::now();
        let (o, seen) = ask(port, None, &user("q"), &Cancel::default());
        let Outcome::Done(t) = o else { panic!("{o:?}") };
        assert_eq!(t.chars().count(), 800);
        assert_eq!(seen.chars().count(), 800);
        assert!(t0.elapsed() < Duration::from_secs(2), "the call did not wait for the silent server");
        assert!(srv.join().unwrap().closed_at.is_some(), "the connection was closed");
    }

    #[test]
    fn a_wait_that_never_ends_is_cut_after_its_limit_and_a_stop_still_wins() {
        let t = Instant::now();
        let c = Cancel::default();
        let r = crate::async_runtime::block_on(limited(&c, 150, std::future::pending::<u8>()));
        assert_eq!(r, Limited::TimedOut);
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        assert_eq!(crate::async_runtime::block_on(limited(&c, 5_000, async { 7u8 })), Limited::Done(7));
        let c = Arc::new(Cancel::default());
        let c2 = c.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            c2.cancel();
        });
        let t = Instant::now();
        assert_eq!(crate::async_runtime::block_on(limited(&c, 5_000, std::future::pending::<u8>())), Limited::Stopped);
        assert!(t.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn cancel_wakes_a_waiting_future_and_is_safe_to_call_twice() {
        let c = Arc::new(Cancel::default());
        let at = cancel_after(&c, 100);
        let r = crate::async_runtime::block_on(c.run(std::future::pending::<()>()));
        assert_eq!(r, None);
        at.join().unwrap();
        c.cancel();
        assert_eq!(crate::async_runtime::block_on(Cancel::default().run(async { 5 })), Some(5));
    }

    /// Run by hand against the owner's 9Router: cargo test --lib live_9router -- --ignored --nocapture
    /// Three short questions at most: the raw byte count of one stream, one streamed answer, one follow-up with the turn before it.
    #[test]
    #[ignore = "needs the owner's 9Router at http://localhost:20128/v1 (the default model only)"]
    fn live_9router_stream_and_follow_up() {
        let ep = net::parse_base("http://localhost:20128/v1").unwrap();
        let model = super::super::DEFAULT_MODEL;
        // The key the owner saved for Mimi (Credential Manager), as the app itself would send it. It is never printed.
        let key = super::super::cred::get();
        eprintln!("saved key present: {}", key.is_some());
        let key = key.as_deref();
        // 1. the size of a real stream, to check STREAM_MAX
        let raw = crate::async_runtime::block_on(async {
            let c = net::client_async(&ep).unwrap();
            let body = serde_json::json!({"model": model, "messages": [{"role":"system","content": SYSTEM}, {"role":"user","content":"Name three colors."}], "max_tokens": 300, "stream": true});
            let mut rb = c.post(format!("{}/chat/completions", ep.base)).json(&body);
            if let Some(v) = net::bearer(key) {
                rb = rb.header(AUTHORIZATION, v);
            }
            let mut r = rb.send().await.unwrap();
            let (status, ctype) = (r.status(), r.headers().get("content-type").map(|v| v.to_str().unwrap_or("").to_string()));
            let (mut bytes, mut chunks) = (0usize, 0usize);
            while let Some(b) = r.chunk().await.unwrap() {
                bytes += b.len();
                chunks += 1;
            }
            (status, ctype, bytes, chunks)
        });
        eprintln!("raw stream: status {} type {:?} bytes {} network chunks {} (STREAM_MAX {})", raw.0, raw.1, raw.2, raw.3, super::super::sse::STREAM_MAX);
        assert!(raw.0.is_success(), "9router did not answer: {}", raw.0);
        assert!(raw.2 < super::super::sse::STREAM_MAX);
        // 2. a streamed answer
        let mut pieces = Vec::new();
        let first = crate::async_runtime::block_on(stream_chat(&ep, model, key, &user("What is a VPN? Two short sentences."), &Cancel::default(), |p| pieces.push(p.to_string())));
        eprintln!("answer 1: {first:?} in {} pieces", pieces.len());
        let Outcome::Done(a1) = first else { panic!("{first:?}") };
        assert!(pieces.len() > 1, "the answer did not stream");
        assert_eq!(pieces.concat().trim(), a1.trim());
        // 3. a follow-up that only makes sense with the turn before it
        let msgs =
            vec![Msg { role: "user", text: "What is a VPN? Two short sentences.".into() }, Msg { role: "assistant", text: a1 }, Msg { role: "user", text: "Say that again in five words.".into() }];
        let second = crate::async_runtime::block_on(stream_chat(&ep, model, key, &msgs, &Cancel::default(), |_| {}));
        eprintln!("answer 2: {second:?}");
        assert!(matches!(second, Outcome::Done(_)));
    }
}
