//! Meeting "Join": the video-call link of a calendar event (Google Meet, Zoom, Teams).
//! The page never sends a URL: it sends the alarm id, Rust looks the link up and checks it again
//! against a short host list before the browser opens it.

use crate::calendar::CalEvent;
use reqwest::Url;
use serde::Serialize;
use std::sync::Mutex;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

/// Only https links to these services may be opened. Anything else (other hosts, http, file:, custom
/// schemes, a look-alike such as "zoom.us.evil.com") is refused.
pub fn allowed(url: &str) -> bool {
    if url.len() >= 800 || url.chars().any(char::is_control) {
        return false;
    }
    let Ok(u) = Url::parse(url) else { return false };
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.port().is_some_and(|p| p != 443) {
        return false;
    }
    let Some(host) = u.host_str() else { return false };
    let host = host.to_ascii_lowercase();
    if ["meet.google.com", "teams.microsoft.com", "teams.live.com", "zoom.us", "zoom.com"].contains(&host.as_str()) {
        return true;
    }
    // A sub-domain of zoom: "us02web.zoom.us". Every label is letters, digits or hyphens.
    ["zoom.us", "zoom.com"].iter().any(|d| {
        host.strip_suffix(d)
            .and_then(|p| p.strip_suffix('.'))
            .is_some_and(|labels| labels.split('.').all(label_ok))
    })
}

/// A DNS label: letters, digits, hyphens; no hyphen at either end.
fn label_ok(l: &str) -> bool {
    !l.is_empty() && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Google wraps links in descriptions: https://www.google.com/url?q=<real link>&sa=...
fn unwrap_google(url: &str) -> String {
    if let Ok(u) = Url::parse(url)
        && u.host_str() == Some("www.google.com")
        && u.path() == "/url"
        && let Some((_, q)) = u.query_pairs().find(|(k, _)| k == "q")
    {
        return q.into_owned();
    }
    url.to_string()
}

/// The first acceptable meeting link in the texts (searched in this order). Handles plain text,
/// <a href="..."> and "&amp;".
pub fn find_meeting_link(texts: &[&str]) -> Option<String> {
    for t in texts {
        let t = t.replace("&amp;", "&");
        for (i, _) in t.match_indices("https://") {
            let rest = &t[i..];
            let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '\\')).unwrap_or(rest.len());
            let cand = unwrap_google(rest[..end].trim_end_matches(['.', ',', ';', ')']));
            if allowed(&cand) {
                return Some(cand);
            }
        }
    }
    None
}

/// The meetings of the last calendar read (the Meetings list). Alarms drop a meeting once it rang; this list keeps it.
static LIST: Mutex<Vec<CalEvent>> = Mutex::new(Vec::new());
const HOUR_MS: i64 = 3_600_000;
const AHEAD_MS: i64 = 2 * 86_400_000;

/// Called with every calendar read (also an empty one: no account means no meetings).
pub fn remember(events: &[CalEvent]) {
    *LIST.lock().unwrap_or_else(|e| e.into_inner()) = events.to_vec();
}

/// One row of the Meetings list. The page never gets the link, only whether Join works.
#[derive(Serialize, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub at: i64,
    pub join: bool,
}

/// Meetings from 1 hour ago to 2 days ahead, soonest first. Join shows only for a link that passes the allow list.
fn rows(events: &[CalEvent], now: i64) -> Vec<Row> {
    let mut v: Vec<Row> = events
        .iter()
        .filter(|e| e.at >= now - HOUR_MS && e.at <= now + AHEAD_MS)
        .map(|e| Row { id: e.id.clone(), title: e.title.clone(), at: e.at, join: allowed(&e.link) })
        .collect();
    v.sort_by_key(|r| r.at);
    v
}

#[tauri::command]
pub fn meetings_list() -> Vec<Row> {
    rows(&LIST.lock().unwrap_or_else(|e| e.into_inner()), crate::alarms::now_ms())
}

/// The link of a meeting id: the list first, the stored alarm second. Both were found by find_meeting_link.
fn link_for(id: &str) -> Option<String> {
    let listed = LIST.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.id == id).map(|e| e.link.clone());
    listed.filter(|l| allowed(l)).or_else(|| crate::alarms::link_of(id))
}

/// "Join" on a notice, the ringing panel or the Meetings list. The link comes from Rust, never from the page.
#[tauri::command]
pub fn meeting_join(app: AppHandle, id: String) -> Result<(), String> {
    let link = link_for(&id).filter(|l| allowed(l)).ok_or("This meeting has no link.")?;
    // Open the parsed form: what was checked is exactly what opens.
    let link = Url::parse(&link).map_err(|e| e.to_string())?.to_string();
    // Test hook: write the host to this file instead of opening a browser.
    if let Some(path) = hook!("MIMI_TEST_NO_OPEN") {
        let host = Url::parse(&link).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
        return std::fs::write(path, host).map_err(|e| e.to_string());
    }
    app.opener().open_url(link, None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allow_list() {
        for ok in [
            "https://meet.google.com/abc-defg-hij",
            "https://teams.microsoft.com/l/meetup-join/19%3ameeting_x%40thread.v2/0?context=%7b%7d",
            "https://teams.live.com/meet/9300",
            "https://zoom.us/j/123456789?pwd=abc",
            "https://us02web.zoom.us/j/123456789",
            "https://acme.zoom.com/j/1",
            "https://MEET.GOOGLE.COM/abc-defg-hij",
            "https://meet.google.com:443/abc",
        ] {
            assert!(allowed(ok), "{ok} must be allowed");
        }
        for bad in [
            "http://meet.google.com/abc",
            "https://evilzoom.us/j/1",
            "https://zoom.us.evil.com/j/1",
            "https://meet.google.com.evil.com/x",
            "https://evil.com/meet.google.com",
            "https://meet.google.com@evil.com/x",
            "https://user:pw@meet.google.com/x",
            "https://meet.google.com:8443/x",
            "https://meet.google.com./x",
            "https://-.zoom.us/x",
            "https://a..zoom.us/x",
            "file:///C:/Windows/System32/calc.exe",
            "ms-msdt:/id x",
            "javascript:alert(1)",
            "https://meet.google.com/a\tb\u{7}",
            "",
        ] {
            assert!(!allowed(bad), "{bad:?} must be refused");
        }
        assert!(!allowed(&format!("https://meet.google.com/{}", "a".repeat(800))));
    }

    #[test]
    fn google_invite_html() {
        let d = r#"Join with Google Meet: <a href="https://meet.google.com/abc-defg-hij?authuser=0&amp;hs=1">https://meet.google.com/abc-defg-hij</a><br>See <a href="https://example.com/doc">doc</a>"#;
        assert_eq!(find_meeting_link(&[d]).as_deref(), Some("https://meet.google.com/abc-defg-hij?authuser=0&hs=1"));
    }

    #[test]
    fn zoom_and_teams_text() {
        let z = "Hi! Join Zoom Meeting\nhttps://us02web.zoom.us/j/84352341234?pwd=QWxl.\nMeeting ID: 843";
        assert_eq!(find_meeting_link(&[z]).as_deref(), Some("https://us02web.zoom.us/j/84352341234?pwd=QWxl"));
        let t = "Microsoft Teams meeting\\nJoin: https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc%40thread.v2/0?context=x\\nOr call";
        assert_eq!(find_meeting_link(&[t]).as_deref(), Some("https://teams.microsoft.com/l/meetup-join/19%3ameeting_abc%40thread.v2/0?context=x"));
    }

    #[test]
    fn first_valid_wins_and_others_are_ignored() {
        let loc = "https://maps.example.com/room-4";
        let desc = "agenda https://evil.com/x https://zoom.us/j/55 https://meet.google.com/zzz-zzzz-zzz";
        assert_eq!(find_meeting_link(&[loc, desc]).as_deref(), Some("https://zoom.us/j/55"));
        assert_eq!(find_meeting_link(&["Room 4B", "no links here", ""]), None);
    }

    fn ev(id: &str, at: i64, link: &str) -> CalEvent {
        CalEvent { id: id.into(), title: id.into(), at, link: link.into() }
    }

    #[test]
    fn list_window_order_and_join_flag() {
        const NOW: i64 = 1_800_000_000_000;
        let events = [
            ev("late", NOW + 3_600_000, "https://meet.google.com/aaa-bbbb-ccc"),
            ev("running", NOW - 1_800_000, "https://meet.google.com/ddd-eeee-fff"),
            ev("evil", NOW + 60_000, "https://meet.google.com.evil.com/x"),
            ev("nolink", NOW + 120_000, ""),
            ev("old", NOW - 2 * HOUR_MS, "https://meet.google.com/old-old-old"),
            ev("far", NOW + AHEAD_MS + 1, "https://meet.google.com/far-far-far"),
        ];
        let r = rows(&events, NOW);
        let ids: Vec<&str> = r.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["running", "evil", "nolink", "late"]);
        assert_eq!(r.iter().map(|x| x.join).collect::<Vec<_>>(), [true, false, false, true]);
        assert!(rows(&[], NOW).is_empty());
    }

    #[test]
    fn javascript_and_userinfo_never_become_join() {
        for bad in ["javascript:alert(1)", "http://meet.google.com/abc", "https://meet.google.com.evil.com/x", "https://meet.google.com@evil.com/x", "https://meet.google.com:evil@evil.com/x"] {
            assert!(!allowed(bad), "{bad}");
            assert_eq!(find_meeting_link(&[bad]), None, "{bad}");
        }
        // A link inside another URL's query is not "allowed" as a whole (only the clean inner link would be found).
        assert!(!allowed("https://evil.com/?u=https://meet.google.com/a"));
    }

    #[test]
    fn google_redirect_is_unwrapped() {
        let d = "https://www.google.com/url?q=https://meet.google.com/abc-defg-hij&sa=D&source=calendar";
        assert_eq!(find_meeting_link(&[d]).as_deref(), Some("https://meet.google.com/abc-defg-hij"));
        // A redirect to anything else stays refused.
        assert_eq!(find_meeting_link(&["https://www.google.com/url?q=https://evil.com/x"]), None);
    }
}
