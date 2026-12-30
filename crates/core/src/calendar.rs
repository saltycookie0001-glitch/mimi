//! Google Calendar link: the Google login (gcal/read.rs) or the calendar's private iCal address (no login, no cost).
//! Every 10 minutes Mimi reads it and makes an alarm for each meeting in the next 2 days.

pub mod clipread;
pub mod feed;
pub mod ical;
pub mod link;
pub mod store;
mod sync;
pub mod watch;
mod zones;

pub use ical::CalEvent;
pub use sync::api_logged_out;

#[cfg(test)]
pub(crate) fn ical_events(text: &str) -> Vec<CalEvent> {
    ical::upcoming(text)
}

use crate::events::{Emit, send};
use serde::Serialize;
use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[derive(Clone, Serialize, Default)]
pub struct CalStatus {
    connected: bool,
    ok: bool,
    events: usize,
    error: String,
    /// "api" (Google login), "ical" (secret address) or "" (nothing worked yet).
    via: &'static str,
    /// At least one calendar link is connected.
    ical: bool,
    /// The connected links (name, provider, masked preview, last read). No address.
    list: Vec<CalInfo>,
    /// Some source failed: the reader looks again in about a minute (not sent to the page).
    #[serde(skip)]
    retry: bool,
}

#[derive(Clone, Serialize)]
pub struct CalInfo {
    id: String,
    name: String,
    provider: String,
    masked: String,
    /// Unix ms of the last good read in this session; 0 = not yet.
    last_sync: i64,
    ok: bool,
}

static NUDGE: OnceLock<Sender<()>> = OnceLock::new();
static STATUS: Mutex<Option<CalStatus>> = Mutex::new(None);

/// The same address rules for every request, also for each redirect target (a redirect must not
/// lead to this PC or the home network). Checks the written address only; `resolves_public` checks what the name points to.
pub(crate) fn public_host(u: &reqwest::Url) -> bool {
    if u.scheme() != "https" {
        return false;
    }
    match u.host() {
        Some(url::Host::Domain(d)) => {
            let d = d.trim_end_matches('.').to_ascii_lowercase(); // "localhost." is localhost too
            d.contains('.') && d != "localhost" && !d.ends_with(".localhost") && !d.ends_with(".local") && !d.ends_with(".internal")
        }
        Some(url::Host::Ipv4(ip)) => public_v4(ip),
        Some(url::Host::Ipv6(_)) | None => false, // a calendar host has a name
    }
}

pub(crate) fn public_v4(ip: std::net::Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast()
        || o[0] == 0 // 0.0.0.0/8
        || (o[0] == 100 && (o[1] & 0xc0) == 64) // 100.64.0.0/10 shared address space
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0.0/24
        || (o[0] == 198 && (o[1] & 0xfe) == 18) // 198.18.0.0/15 benchmarking
        || o[0] >= 240) // reserved
}

pub(crate) fn public_v6(ip: std::net::Ipv6Addr) -> bool {
    let s = ip.segments();
    !(ip.is_loopback() || ip.is_unspecified() || ip.is_multicast()
        || ip.to_ipv4().is_some_and(|v| !public_v4(v)) // IPv4-mapped (::ffff:a.b.c.d) and the old IPv4-compatible form
        || (s[0] & 0xffc0) == 0xfec0 // site local (old, deprecated)
        || (s[0] == 0x2001 && s[1] == 0) // Teredo tunnels
        || (s[0] & 0xfe00) == 0xfc00 // unique local
        || (s[0] & 0xffc0) == 0xfe80 // link local
        || s[0] == 0x2002 // 6to4 and NAT64 can hide a private IPv4 address
        || (s[0] == 0x64 && s[1] == 0xff9b))
}

/// Keeps only public addresses of a resolved name. Used by the client's own resolver, so the address that is
/// checked is the address that is connected (no gap for DNS rebinding), also at every redirect hop.
fn only_public(list: Vec<std::net::SocketAddr>) -> Vec<std::net::SocketAddr> {
    use std::net::IpAddr;
    list.into_iter()
        .filter(|s| match s.ip() {
            IpAddr::V4(v) => public_v4(v),
            IpAddr::V6(v) => public_v6(v),
        })
        .collect()
}

pub(crate) struct PublicOnly;

impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            use std::net::ToSocketAddrs;
            // The lookup blocks, so it runs on a worker thread; the client's total timeout still ends the request.
            let found = crate::async_runtime::spawn_blocking(move || (name.as_str(), 0).to_socket_addrs().map(|i| i.collect::<Vec<_>>()))
                .await
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
            let ok = only_public(found);
            if ok.is_empty() {
                return Err("the address points to a private or unknown host".into());
            }
            Ok(Box::new(ok.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// Redirect rule: at most 3 hops, each https, public, and not pointing at a private address.
fn redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|a| {
        if a.previous().len() > 3 {
            a.error("too many redirects")
        } else if public_host(a.url()) {
            a.follow()
        } else {
            a.error("redirect to a private or non-https address refused")
        }
    })
}
pub fn calendar_status() -> CalStatus {
    STATUS.lock().unwrap().clone().unwrap_or_else(|| {
        let l = store::load().calendars;
        CalStatus { connected: !l.is_empty(), ical: !l.is_empty(), ..Default::default() }
    })
}

/// Test hook: MIMI_TEST_MEETING=1 adds one fake meeting with a Meet link that starts 70 s after Mimi starts.
fn test_meeting(mut ev: Vec<CalEvent>) -> Vec<CalEvent> {
    static AT: OnceLock<i64> = OnceLock::new();
    if hook!("MIMI_TEST_MEETING").is_some_and(|v| v == "1") {
        let at = *AT.get_or_init(|| crate::alarms::now_ms() + 70_000);
        ev.push(CalEvent { id: "cal:test-meeting:1".into(), title: "Test meeting".into(), at, link: "https://meet.google.com/abc-defg-hij".into() });
    }
    ev
}

/// Asks the reader thread for a new look now (after a login, a logout or a new meeting).
pub fn refresh() {
    if let Some(n) = NUDGE.get() {
        let _ = n.send(());
    }
}

fn publish(emit: &Emit, st: &CalStatus) {
    send(emit, "calendar", st);
}

pub fn spawn(dir: &Path, emit: &Emit) {
    {
        store::init(dir.to_path_buf());
        store::migrate_at_start(); // an old plain-text address moves into Credential Manager
    }
    let (tx, rx) = mpsc::channel();
    let _ = NUDGE.set(tx);
    let emit = emit.clone();
    std::thread::spawn(move || {
        let http = feed::client(20);
        let mut reader = sync::Reader::new();
        loop {
            // A panic in one round (odd calendar data) must not stop the reader for good.
            let st = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sync::read_all(&emit, &http, &mut reader))).unwrap_or_else(|_| {
                eprintln!("calendar: a reading round failed unexpectedly; trying again soon");
                CalStatus { connected: true, error: "The calendar could not be read.".into(), retry: true, ..Default::default() }
            });
            let wait = if st.retry { 60 } else { 600 }; // after a failure, look again soon
            *STATUS.lock().unwrap() = Some(st.clone());
            publish(&emit, &st);
            let _ = rx.recv_timeout(Duration::from_secs(wait));
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn emits_calendar_status() {
        let (emit, seen) = crate::events::recorder();
        let info = super::CalInfo { id: "0123456789ab".into(), name: "Work".into(), provider: "google".into(), masked: "m".into(), last_sync: 5, ok: true };
        // Never spawn() or read_all() here: they read the Credential Manager.
        super::publish(&emit, &super::CalStatus { connected: true, ok: true, events: 2, via: "ical", ical: true, list: vec![info], retry: true, ..Default::default() });
        assert_eq!(
            seen(),
            [
                r#"calendar {"connected":true,"ok":true,"events":2,"error":"","via":"ical","ical":true,"list":[{"id":"0123456789ab","name":"Work","provider":"google","masked":"m","last_sync":5,"ok":true}]}"#
            ]
        );
    }

    #[test]
    fn the_resolver_drops_private_addresses() {
        let a = |s: &str| s.parse::<std::net::SocketAddr>().unwrap();
        let out = super::only_public(vec![a("127.0.0.1:0"), a("93.184.216.34:0"), a("[::1]:0"), a("10.0.0.2:0"), a("[2606:4700::1]:0")]);
        assert_eq!(out, vec![a("93.184.216.34:0"), a("[2606:4700::1]:0")]);
    }

    #[test]
    fn redirect_targets_follow_the_same_rules() {
        let ok = |s: &str| super::public_host(&reqwest::Url::parse(s).unwrap());
        assert!(ok("https://calendar.google.com/x"));
        for bad in [
            "http://calendar.google.com/x",
            "https://127.0.0.1/x",
            "https://192.168.0.1/x",
            "https://localhost/x",
            "https://localhost./x",
            "https://[::1]/x",
            "https://169.254.169.254/latest",
            "https://printer.local/x",
            "https://printer.local./x",
            "https://100.64.0.1/x",
            "https://0.0.0.0/x",
            "https://224.0.0.1/x",
            "https://198.18.0.1/x",
        ] {
            assert!(!ok(bad), "{bad} must be refused");
        }
    }

    /// A server that redirects to a private address: the client must refuse to follow (the first request goes to a local test server).
    #[test]
    fn a_redirect_to_a_private_address_is_not_followed() {
        use std::io::{Read, Write};
        let srv = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = srv.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut s, _)) = srv.accept() else { return };
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let _ = s.write_all(format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/secret\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes());
            }
        });
        let http = reqwest::blocking::Client::builder().redirect(super::redirect_policy()).timeout(std::time::Duration::from_secs(5)).build().unwrap();
        let err = http.get(format!("http://127.0.0.1:{port}/start")).send().unwrap_err();
        assert!(err.is_redirect(), "the redirect must be refused, got: {err}");
        drop(t); // the thread ends with the process; it may still wait for a second request
    }

    #[test]
    fn odd_ical_text_does_not_crash() {
        let t = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:x\nDTSTART:2026é1216T090000\nRRULE:FREQ=WEEKLY;BYDAY=éM,1ü\nEND:VEVENT\nEND:VCALENDAR\n";
        let _ = super::ical::upcoming(t);
    }
}
