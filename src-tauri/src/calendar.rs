//! Google Calendar link: the Google login (gcal/read.rs) or the calendar's private iCal address (no login, no cost).
//! Every 10 minutes Mimi reads it and makes an alarm for each meeting in the next 2 days.

mod ical;

pub use ical::CalEvent;

#[cfg(test)]
pub(crate) fn ical_events(text: &str) -> Vec<CalEvent> {
    ical::upcoming(text)
}

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Default, Serialize, Deserialize)]
struct Config {
    #[serde(default)]
    ical_url: String,
}

#[derive(Clone, Serialize, Default)]
pub struct CalStatus {
    connected: bool,
    ok: bool,
    events: usize,
    error: String,
    /// "api" (Google login), "ical" (secret address) or "" (nothing worked yet).
    via: &'static str,
    /// An iCal address is saved (the Settings button can change or remove it).
    ical: bool,
}

static PATH: OnceLock<PathBuf> = OnceLock::new();
static NUDGE: OnceLock<Sender<()>> = OnceLock::new();
static STATUS: Mutex<Option<CalStatus>> = Mutex::new(None);

fn load() -> Config {
    PATH.get().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// The secret address must be an https .ics link (Google: calendar.google.com/calendar/ical/...).
/// Security: no local or private hosts, so a pasted address cannot reach this PC or the home network.
fn valid(url: &str) -> bool {
    if !(url.starts_with("https://") && url.len() < 600 && (url.contains("/ical/") || url.ends_with(".ics")) && !url.contains(char::is_whitespace)) {
        return false;
    }
    reqwest::Url::parse(url).is_ok_and(|u| public_host(&u))
}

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

/// The name must not point at a private address (a public name can be made to point at 127.0.0.1).
/// Blocking: call it from a worker thread. An address that cannot be looked up counts as not public.
// ponytail: the name is looked up here and again by reqwest (DNS rebinding in that gap is not covered). Upgrade: a custom resolver.
fn resolves_public(u: &reqwest::Url) -> bool {
    use std::net::{IpAddr, ToSocketAddrs};
    match u.host() {
        Some(url::Host::Domain(d)) => (d, 443).to_socket_addrs().is_ok_and(|it| {
            let mut any = false;
            it.into_iter().all(|s| {
                any = true;
                match s.ip() {
                    IpAddr::V4(v4) => public_v4(v4),
                    IpAddr::V6(v6) => public_v6(v6),
                }
            }) && any
        }),
        _ => true, // an IP address was already checked by public_host
    }
}

/// Redirect rule: at most 3 hops, each https, public, and not pointing at a private address.
fn redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|a| {
        if a.previous().len() > 3 {
            a.error("too many redirects")
        } else if public_host(a.url()) && resolves_public(a.url()) {
            a.follow()
        } else {
            a.error("redirect to a private or non-https address refused")
        }
    })
}

#[tauri::command]
pub fn calendar_set(url: String) -> Result<(), String> {
    let url = url.trim().to_string();
    if !url.is_empty() && !valid(&url) {
        return Err("Paste the \"Secret address in iCal format\" (https://…/basic.ics).".into());
    }
    let p = PATH.get().ok_or("no config folder")?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(p, serde_json::to_string_pretty(&Config { ical_url: url }).unwrap()).map_err(|e| e.to_string())?;
    if let Some(n) = NUDGE.get() {
        let _ = n.send(());
    }
    Ok(())
}

#[tauri::command]
pub fn calendar_status() -> CalStatus {
    STATUS.lock().unwrap().clone().unwrap_or(CalStatus { connected: !load().ical_url.is_empty(), ..Default::default() })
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

#[derive(Clone, Copy, PartialEq, Debug)]
enum Src {
    Api,
    Ical,
}

impl Src {
    fn name(self) -> &'static str {
        if self == Src::Api { "api" } else { "ical" }
    }
}

/// Which sources to try, in order. A Google login ("on") comes first and the iCal address is the fallback;
/// an expired login leaves only the iCal address; with neither there are no events.
fn sources(gcal_state: &str, ical_set: bool) -> Vec<Src> {
    let mut v = vec![];
    if gcal_state == "on" {
        v.push(Src::Api);
    }
    if ical_set {
        v.push(Src::Ical);
    }
    v
}

/// Reads the secret iCal address. The address is checked again at every fetch (its name may point somewhere else by now).
fn from_ical(http: &reqwest::blocking::Client, url: &str) -> Result<Vec<CalEvent>, String> {
    if !reqwest::Url::parse(url).is_ok_and(|u| public_host(&u) && resolves_public(&u)) {
        return Err("The address points to a private or unknown host.".into());
    }
    let text = http.get(url).send().and_then(|r| r.error_for_status()).and_then(|r| r.text()).map_err(|e| e.without_url().to_string())?;
    // A login or error page can come back as "200 OK": that is not a calendar.
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("The address did not return a calendar.".into());
    }
    Ok(ical::upcoming(&text))
}

/// Asks the reader thread for a new look now (after a login, a logout or a new meeting).
pub fn refresh() {
    if let Some(n) = NUDGE.get() {
        let _ = n.send(());
    }
}

pub fn spawn(app: &AppHandle) {
    if let Ok(dir) = app.path().app_config_dir() {
        let _ = PATH.set(dir.join("calendar.json"));
    }
    let (tx, rx) = mpsc::channel();
    let _ = NUDGE.set(tx);
    let app = app.clone();
    std::thread::spawn(move || {
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(20))
            .https_only(true) // redirects to http:// are refused too
            .redirect(redirect_policy()) // every hop is checked like the pasted address
            .build().unwrap_or_default();
        loop {
            let url = load().ical_url;
            let gs = crate::gcal::state();
            let order = sources(gs, !url.is_empty());
            let st = if order.is_empty() {
                crate::alarms::set_calendar(test_meeting(vec![]));
                CalStatus::default()
            } else {
                // The first source that works wins. When all fail, the old calendar alarms stay (network down).
                let mut st = CalStatus { connected: true, ..Default::default() };
                for src in order {
                    let got = match src {
                        Src::Api => tauri::async_runtime::block_on(crate::gcal::list_events(&app)),
                        Src::Ical => from_ical(&http, &url),
                    };
                    match got {
                        Ok(ev) => {
                            let ev = test_meeting(ev);
                            st = CalStatus { connected: true, ok: true, events: ev.len(), error: String::new(), via: src.name(), ical: false };
                            crate::alarms::set_calendar(ev);
                            break;
                        }
                        Err(e) => st.error = e,
                    }
                }
                st
            };
            let st = CalStatus { ical: !url.is_empty(), ..st };
            *STATUS.lock().unwrap() = Some(st.clone());
            let _ = app.emit("calendar", st);
            let _ = rx.recv_timeout(Duration::from_secs(600));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{sources, valid, Src};

    #[test]
    fn source_order() {
        assert_eq!(sources("on", true), [Src::Api, Src::Ical]);
        assert_eq!(sources("on", false), [Src::Api]);
        assert_eq!(sources("expired", true), [Src::Ical]);
        assert_eq!(sources("off", true), [Src::Ical]);
        assert!(sources("expired", false).is_empty() && sources("off", false).is_empty());
    }

    #[test]
    fn calendar_address_is_public_https() {
        assert!(valid("https://calendar.google.com/calendar/ical/abc%40group/private-x/basic.ics"));
        for bad in ["http://calendar.google.com/calendar/ical/x/basic.ics", "https://localhost/x.ics", "https://127.0.0.1/x.ics",
            "https://192.168.1.1/ical/x", "https://10.0.0.5/x.ics", "https://169.254.169.254/x.ics", "https://nas.local/x.ics",
            "https://[::1]/x.ics", "https://intranet/x.ics", "file:///C:/x.ics"] {
            assert!(!valid(bad), "{bad} must be refused");
        }
    }

    #[test]
    fn redirect_targets_follow_the_same_rules() {
        let ok = |s: &str| super::public_host(&reqwest::Url::parse(s).unwrap());
        assert!(ok("https://calendar.google.com/x"));
        for bad in ["http://calendar.google.com/x", "https://127.0.0.1/x", "https://192.168.0.1/x", "https://localhost/x", "https://localhost./x", "https://[::1]/x", "https://169.254.169.254/latest", "https://printer.local/x", "https://printer.local./x",
            "https://100.64.0.1/x", "https://0.0.0.0/x", "https://224.0.0.1/x", "https://198.18.0.1/x"] {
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
