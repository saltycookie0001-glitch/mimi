//! Ask Mimi: every network step. The rules, in one place:
//! - https for every host that is not this PC; plain http only for localhost, 127.x and ::1.
//! - A host that is not this PC must be public: names are looked up here, every answer is checked
//!   (no private, link-local or loopback address), and the client is pinned to the checked addresses,
//!   so the name cannot change between the check and the request (DNS rebinding).
//! - No redirects at all (a redirect could carry the key and the question somewhere else).
//! - ponytail: for a web host the system proxy (if any) is used, and a proxy resolves the name itself, so the address
//!   check cannot cover it. Upgrade: a "no proxy" option in Settings.
//! - The address has no user name, query or fragment. The key goes only into the Authorization header.

use crate::calendar::{public_host, public_v4, public_v6};
use reqwest::blocking::{Client, RequestBuilder};
use reqwest::header::{AUTHORIZATION, HeaderValue};
use reqwest::{StatusCode, Url};
use serde::Deserialize;
use std::io::Read;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::Duration;

const BODY_MAX: u64 = 64 * 1024;
pub const ANSWER_MAX: usize = 800;
pub const SYSTEM: &str = "Answer in at most three short sentences. No markdown.";

pub struct Endpoint {
    /// The base address without a closing slash.
    pub base: String,
    pub host: String,
    /// scheme://host[:port]: the key and the owner's agreement belong to this, not to the host alone.
    pub origin: String,
    pub loopback: bool,
    url: Url,
}

fn is_loopback_name(h: &str) -> bool {
    h == "localhost"
}

/// Checks the written address. Does no network call.
pub fn parse_base(s: &str) -> Result<Endpoint, String> {
    let bad = |m: &str| Err(m.to_string());
    let s = s.trim();
    if s.is_empty() || s.len() > 200 || s.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return bad("The address is empty or too long.");
    }
    let Ok(url) = Url::parse(s) else { return bad("That is not a web address.") };
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
        return bad("The address must not have a user name, a query or a #.");
    }
    let path = url.path().trim_end_matches('/');
    if s.contains("..") || path.len() > 100 || path.contains('%') || !path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/-_.~".contains(&b)) {
        return bad("The address path has odd characters.");
    }
    let loopback = match url.host() {
        Some(url::Host::Domain(d)) => is_loopback_name(d.trim_end_matches('.').to_ascii_lowercase().as_str()),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => return bad("That is not a web address."),
    };
    match (url.scheme(), loopback) {
        ("http" | "https", true) => {}
        ("https", false) if public_host(&url) => {}
        ("http", false) => return bad("Use https:// (plain http is only for this PC)."),
        _ => return bad("Use a public https:// address."),
    }
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let origin = format!("{}://{}{}", url.scheme(), host, url.port().map(|p| format!(":{p}")).unwrap_or_default());
    Ok(Endpoint { base: format!("{origin}{path}"), origin, host, loopback, url })
}

/// What the name points to now (None: it does not resolve, for example when offline).
fn resolve(ep: &Endpoint) -> Option<Vec<SocketAddr>> {
    let port = ep.url.port_or_known_default().unwrap_or(443);
    (ep.url.host_str().unwrap_or_default(), port).to_socket_addrs().ok().map(Iterator::collect)
}

/// This PC for a loopback endpoint, a public address for any other.
fn addrs_ok(ep: &Endpoint, addrs: &[SocketAddr]) -> bool {
    let ok = |a: &SocketAddr| match a.ip() {
        IpAddr::V4(v) => if ep.loopback { v.is_loopback() } else { public_v4(v) },
        IpAddr::V6(v) => if ep.loopback { v.is_loopback() } else { public_v6(v) },
    };
    !addrs.is_empty() && addrs.iter().all(ok)
}

/// The addresses to connect to, all checked. An empty, unresolved or mixed answer is refused.
fn checked_addrs(ep: &Endpoint) -> Result<Vec<SocketAddr>, String> {
    let addrs = resolve(ep).ok_or("The address does not resolve.")?;
    if addrs_ok(ep, &addrs) { Ok(addrs) } else { Err("The address points to a private place.".into()) }
}

/// For Settings: refuse an address whose name already points at a private place (a public name such as
/// 127.0.0.1.nip.io can). A name that does not resolve (offline) passes here; every use checks again.
pub fn refuse_private(ep: &Endpoint) -> Result<(), String> {
    match resolve(ep) {
        Some(a) if !addrs_ok(ep, &a) => Err("That address points to a private place.".into()),
        _ => Ok(()),
    }
}

fn client(ep: &Endpoint, secs: u64) -> Result<Client, String> {
    let mut b = Client::builder()
        .timeout(Duration::from_secs(secs))
        .redirect(reqwest::redirect::Policy::none())
        .https_only(!ep.loopback)
        .user_agent(concat!("Mimi/", env!("CARGO_PKG_VERSION")));
    if ep.loopback {
        b = b.no_proxy(); // a company proxy must not see (or break) a call to this PC
    }
    if let Some(url::Host::Domain(d)) = ep.url.host() {
        b = b.resolve_to_addrs(d, &checked_addrs(ep)?); // pinned: checked once, used for the request
    }
    b.build().map_err(|_| "Could not start the connection.".to_string())
}

fn authed(rb: RequestBuilder, key: Option<&str>) -> RequestBuilder {
    match key.and_then(|k| HeaderValue::from_str(&format!("Bearer {k}")).ok()) {
        Some(mut v) => {
            v.set_sensitive(true); // never shown in debug output
            rb.header(AUTHORIZATION, v)
        }
        None => rb,
    }
}

#[derive(Debug, PartialEq)]
pub enum Probe {
    Ready,
    NeedsKey,
    Off,
}

pub fn probe_status(code: StatusCode) -> Probe {
    match code.as_u16() {
        401 | 403 => Probe::NeedsKey,
        200..=299 | 400..=499 => Probe::Ready,
        _ => Probe::Off,
    }
}

/// Does the address answer? GET {base}/models. Any answer except 3xx and 5xx counts.
pub fn probe(ep: &Endpoint, key: Option<&str>) -> Probe {
    let secs = if ep.loopback { 2 } else { 6 };
    let Ok(c) = client(ep, secs) else { return Probe::Off };
    match authed(c.get(format!("{}/models", ep.base)), key).send() {
        Ok(r) => probe_status(r.status()),
        Err(_) => Probe::Off,
    }
}

#[derive(Deserialize)]
struct Reply {
    #[serde(default)]
    choices: Vec<Choice>,
}
#[derive(Deserialize)]
struct Choice {
    message: Option<Msg>,
}
#[derive(Deserialize)]
struct Msg {
    content: Option<String>,
}

/// Plain text only: no control characters, no long runs of blank lines, at most 800 characters.
pub fn clean_answer(s: &str) -> String {
    let t: String = s.chars().map(|c| if c == '\n' { c } else if c.is_control() { ' ' } else { c }).take(ANSWER_MAX).collect();
    let mut out = String::new();
    for line in t.trim().lines().map(str::trim_end) {
        if line.is_empty() && out.ends_with("\n\n") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

pub fn parse_reply(body: &[u8]) -> Result<String, String> {
    let r: Reply = serde_json::from_slice(body).map_err(|_| "unreadable answer".to_string())?;
    let text = r.choices.into_iter().next().and_then(|c| c.message).and_then(|m| m.content).map(|c| clean_answer(&c)).unwrap_or_default();
    if text.is_empty() { Err("empty answer".into()) } else { Ok(text) }
}

/// One question. The error text is for the owner: short, and it never holds the address, the key or the question.
pub fn chat(ep: &Endpoint, model: &str, key: Option<&str>, prompt: &str) -> Result<String, String> {
    let down = || "Ask Mimi is not available right now.".to_string();
    let c = client(ep, 60).map_err(|_| down())?;
    let body = serde_json::json!({
        "model": model,
        "messages": [{"role": "system", "content": SYSTEM}, {"role": "user", "content": prompt}],
        "max_tokens": 300, "temperature": 0.5, "stream": false,
    });
    let resp = authed(c.post(format!("{}/chat/completions", ep.base)), key).json(&body).send().map_err(|_| down())?;
    match resp.status().as_u16() {
        200..=299 => {}
        401 | 403 => return Err("The key was refused. Check it in Settings.".into()),
        429 => return Err("Too many questions. Try again soon.".into()),
        _ => return Err(down()),
    }
    let mut buf = Vec::new();
    resp.take(BODY_MAX + 1).read_to_end(&mut buf).map_err(|_| down())?;
    if buf.len() as u64 > BODY_MAX {
        return Err(down());
    }
    parse_reply(&buf).map_err(|_| down())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn address_rules() {
        for ok in ["http://localhost:20128/v1", "http://127.0.0.1:20128/v1/", "http://[::1]:8080/v1", "https://localhost/v1", "https://api.openai.com/v1",
            "https://openrouter.ai/api/v1", "https://generativelanguage.googleapis.com/v1beta/openai", "https://example.com", "https://HTTP.example.com/v1"] {
            assert!(parse_base(ok).is_ok(), "{ok} must be allowed");
        }
        for bad in ["", "ftp://example.com/v1", "file:///C:/x", "http://example.com/v1", "http://192.168.1.5/v1", "http://localhost.evil.com/v1", "https://192.168.1.5/v1",
            "https://10.0.0.1/v1", "https://169.254.169.254/latest", "https://[::1]x/v1", "https://[2001:db8::1]/v1", "https://intranet/v1", "https://nas.local/v1",
            "https://user:pw@example.com/v1", "https://example.com/v1?x=1", "https://example.com/v1#frag", "https://example.com/a/../b", "https://example.com/a%2e%2e/b",
            "https://example.com/v 1", "https://exa mple.com", "https://0.0.0.0/v1", "https://100.64.0.1/v1", "http://127.0.0.1.evil.com/v1", "not a url", "javascript:alert(1)",
            "http://169.254.169.254/v1", "http://0.0.0.0/v1", "https://example.com:99999/v1", "https://evil.com\\.openai.com/v1", "https://example.com/a\\b"] {
            assert!(parse_base(bad).is_err(), "{bad:?} must be refused");
        }
        let e = parse_base(" http://LOCALHOST:20128/v1/ ").unwrap();
        assert_eq!((e.base.as_str(), e.host.as_str(), e.origin.as_str(), e.loopback), ("http://localhost:20128/v1", "localhost", "http://localhost:20128", true));
        assert_eq!(parse_base("https://API.example.com/v1").unwrap().origin, "https://api.example.com");
        assert!(!parse_base("https://api.openai.com/v1").unwrap().loopback);
        assert!(parse_base(&format!("https://example.com/{}", "a".repeat(120))).is_err());
    }

    #[test]
    fn answers_are_cleaned_and_cut() {
        assert_eq!(clean_answer("  Hi\u{7} there \r\n\n\n\n Bye "), "Hi  there\n\n Bye");
        assert_eq!(clean_answer(&"x".repeat(2000)).chars().count(), ANSWER_MAX);
        assert_eq!(clean_answer("\u{1b}[31m"), "[31m");
        assert_eq!(parse_reply(br#"{"choices":[{"message":{"content":"Hello!"}}]}"#).unwrap(), "Hello!");
        for bad in [&br#"{}"#[..], b"[]", b"nope", br#"{"choices":[]}"#, br#"{"choices":[{"message":null}]}"#, br#"{"choices":[{"message":{"content":null}}]}"#, br#"{"choices":[{"message":{"content":"  "}}]}"#] {
            assert!(parse_reply(bad).is_err());
        }
    }

    #[test]
    fn probe_codes() {
        assert_eq!(probe_status(StatusCode::OK), Probe::Ready);
        assert_eq!(probe_status(StatusCode::NOT_FOUND), Probe::Ready);
        assert_eq!(probe_status(StatusCode::UNAUTHORIZED), Probe::NeedsKey);
        assert_eq!(probe_status(StatusCode::FORBIDDEN), Probe::NeedsKey);
        assert_eq!(probe_status(StatusCode::FOUND), Probe::Off);
        assert_eq!(probe_status(StatusCode::BAD_GATEWAY), Probe::Off);
    }

    /// A one-shot local server: reads the request, answers with `reply`, returns the request text.
    fn serve(reply: String) -> (u16, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut buf = vec![0u8; 8192];
            let mut got = 0;
            while let Ok(n) = s.read(&mut buf[got..]) {
                got += n;
                let t = String::from_utf8_lossy(&buf[..got]).to_string();
                // headers done and the whole body arrived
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
            let _ = s.write_all(reply.as_bytes());
            String::from_utf8_lossy(&buf[..got]).to_string()
        });
        (port, h)
    }
    fn http(status: &str, extra: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    #[test]
    fn chat_sends_the_key_only_as_a_header_and_reads_the_answer() {
        let (port, srv) = serve(http("200 OK", "Content-Type: application/json\r\n", r#"{"choices":[{"message":{"content":"Hi!"}}]}"#));
        let ep = parse_base(&format!("http://127.0.0.1:{port}/v1")).unwrap();
        assert_eq!(chat(&ep, "m1", Some("sk-test-123"), "Say hi").unwrap(), "Hi!");
        let req = srv.join().unwrap().to_ascii_lowercase();
        assert!(req.starts_with("post /v1/chat/completions"), "{req}");
        assert!(req.contains("authorization: bearer sk-test-123"));
        assert!(req.contains(r#""model":"m1""#) && req.contains("say hi") && req.contains(r#""stream":false"#));
        assert!(req.contains("user-agent: mimi/"));
    }

    #[test]
    fn no_key_means_no_header() {
        let (port, srv) = serve(http("200 OK", "", r#"{"choices":[{"message":{"content":"ok"}}]}"#));
        chat(&parse_base(&format!("http://127.0.0.1:{port}/v1")).unwrap(), "m", None, "q").unwrap();
        assert!(!srv.join().unwrap().to_ascii_lowercase().contains("authorization"));
    }

    #[test]
    fn a_redirect_is_not_followed_and_errors_are_short() {
        let (port, srv) = serve(http("302 Found", "Location: http://127.0.0.1:9/steal\r\n", ""));
        let ep = parse_base(&format!("http://127.0.0.1:{port}/v1")).unwrap();
        let e = chat(&ep, "m", Some("sk-secret-key"), "my private question").unwrap_err();
        assert_eq!(e, "Ask Mimi is not available right now.");
        assert!(!e.contains("secret") && !e.contains("127.0.0.1") && !e.contains("private"));
        srv.join().unwrap();
        let (port, srv) = serve(http("401 Unauthorized", "", "{}"));
        let e = chat(&parse_base(&format!("http://127.0.0.1:{port}/v1")).unwrap(), "m", Some("k"), "q").unwrap_err();
        assert!(e.contains("key was refused"));
        srv.join().unwrap();
        let (port, srv) = serve(http("200 OK", "", &"x".repeat(70_000)));
        assert!(chat(&parse_base(&format!("http://127.0.0.1:{port}/v1")).unwrap(), "m", None, "q").is_err(), "an oversized answer is refused");
        srv.join().unwrap();
    }

    #[test]
    fn probe_follows_the_status() {
        let (port, srv) = serve(http("401 Unauthorized", "", "{}"));
        assert_eq!(probe(&parse_base(&format!("http://127.0.0.1:{port}/v1")).unwrap(), None), Probe::NeedsKey);
        assert!(srv.join().unwrap().starts_with("GET /v1/models"));
        let dead = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port(); // closed again at once
        assert_eq!(probe(&parse_base(&format!("http://127.0.0.1:{dead}/v1")).unwrap(), None), Probe::Off);
    }

    #[test]
    fn addresses_are_checked_by_kind() {
        let sa = |s: &str| s.parse::<SocketAddr>().unwrap();
        let web = parse_base("https://api.example.com/v1").unwrap();
        let this_pc = parse_base("http://localhost:20128/v1").unwrap();
        assert!(addrs_ok(&web, &[sa("93.184.216.34:443"), sa("[2606:2800:220:1:248:1893:25c8:1946]:443")]));
        for bad in ["127.0.0.1:443", "10.1.2.3:443", "192.168.0.9:443", "169.254.169.254:443", "[::1]:443", "[fe80::1]:443", "[::ffff:10.0.0.1]:443", "[fd00::1]:443"] {
            assert!(!addrs_ok(&web, &[sa("93.184.216.34:443"), sa(bad)]), "{bad} must stop a web address (mixed answers too)");
        }
        assert!(!addrs_ok(&web, &[]));
        assert!(addrs_ok(&this_pc, &[sa("127.0.0.1:1"), sa("[::1]:1")]));
        assert!(!addrs_ok(&this_pc, &[sa("93.184.216.34:1")]), "a PC address must stay on this PC");
    }

    #[test]
    fn a_name_that_points_at_a_private_address_is_refused() {
        // "localhost" is allowed as a loopback endpoint, but a public-looking name must not resolve to loopback.
        let ep = Endpoint { base: String::new(), host: "localhost".into(), origin: String::new(), loopback: false, url: Url::parse("https://localhost/v1").unwrap() };
        assert!(checked_addrs(&ep).is_err(), "loopback answers are not public");
        let ep = parse_base("http://localhost:1/v1").unwrap();
        assert!(checked_addrs(&ep).is_ok(), "loopback answers are fine for a loopback endpoint");
    }
}
