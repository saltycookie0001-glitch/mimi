//! Google Calendar link through the calendar's private iCal address (no login, no cost).
//! Every 10 minutes Mimi reads it and makes an alarm for each meeting in the next 2 days.

mod ical;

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
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    match u.host() {
        Some(url::Host::Domain(d)) => {
            let d = d.to_ascii_lowercase();
            d.contains('.') && d != "localhost" && !d.ends_with(".localhost") && !d.ends_with(".local") && !d.ends_with(".internal")
        }
        Some(url::Host::Ipv4(ip)) => !(ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified() || ip.is_broadcast()),
        Some(url::Host::Ipv6(_)) | None => false, // a calendar host has a name
    }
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
            .redirect(reqwest::redirect::Policy::limited(3))
            .build().unwrap_or_default();
        loop {
            let url = load().ical_url;
            let st = if url.is_empty() {
                crate::alarms::set_calendar(vec![]);
                CalStatus::default()
            } else {
                match http.get(&url).send().and_then(|r| r.error_for_status()).and_then(|r| r.text()) {
                    // A login or error page can come back as "200 OK": that is not a calendar.
                    Ok(text) if !text.contains("BEGIN:VCALENDAR") => {
                        CalStatus { connected: true, ok: false, events: 0, error: "The address did not return a calendar.".into() }
                    }
                    Ok(text) => {
                        let ev = ical::upcoming(&text);
                        let n = ev.len();
                        crate::alarms::set_calendar(ev);
                        CalStatus { connected: true, ok: true, events: n, error: String::new() }
                    }
                    // Keep the old calendar alarms when the network is down.
                    Err(e) => CalStatus { connected: true, ok: false, events: 0, error: e.without_url().to_string() },
                }
            };
            *STATUS.lock().unwrap() = Some(st.clone());
            let _ = app.emit("calendar", st);
            let _ = rx.recv_timeout(Duration::from_secs(600));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::valid;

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
    fn odd_ical_text_does_not_crash() {
        let t = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:x\nDTSTART:2026é1216T090000\nRRULE:FREQ=WEEKLY;BYDAY=éM,1ü\nEND:VEVENT\nEND:VCALENDAR\n";
        let _ = super::ical::upcoming(t);
    }
}
