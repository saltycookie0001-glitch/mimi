//! Fetching one calendar feed: https only, public hosts only (also for redirects), 10 MB at most.
//! Errors are short English sentences for the page; they never hold the address.

use std::io::Read;
use std::time::Duration;

pub const MAX_BYTES: u64 = 10 * 1024 * 1024;
const TOTAL: Duration = Duration::from_secs(60);

pub fn client(secs: u64) -> reqwest::blocking::Client {
    // No fallback to a default client: that one would follow any redirect.
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(secs))
        .https_only(true) // redirects to http:// are refused too
        .redirect(super::redirect_policy()) // every hop is checked like the pasted address
        .dns_resolver(std::sync::Arc::new(super::PublicOnly)) // private addresses are dropped at connect time
        // ponytail: no system proxy, so the resolver check cannot be bypassed; proxy-only networks are not supported yet.
        .no_proxy()
        .referer(false) // the secret address must not go to a redirect target as a Referer
        .build()
        .expect("calendar HTTP client")
}

fn failed(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "The calendar took too long to answer.".into()
    } else if e.is_redirect() {
        "The link redirects to an unsafe address.".into()
    } else {
        "Could not reach the calendar. Check the internet.".into()
    }
}

/// The text of the feed. The address is checked again at every fetch (its name may point somewhere else by now).
pub fn fetch(http: &reqwest::blocking::Client, url: &str) -> Result<String, String> {
    if !reqwest::Url::parse(url).is_ok_and(|u| super::public_host(&u)) {
        return Err("The address points to a private or unknown host.".into());
    }
    // The client's timeout counts per read; this one ends the whole request, so a slow server cannot hold the reader.
    let r = http.get(url).timeout(TOTAL).send().map_err(|e| failed(&e.without_url()))?;
    let code = r.status();
    let charset = r.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).map(|v| v.to_ascii_lowercase()).unwrap_or_default();
    if matches!(code.as_u16(), 401 | 403 | 404 | 410) {
        return Err("Calendar not found. Check that you copied the whole link.".into());
    }
    if !code.is_success() {
        return Err(format!("The calendar server answered {}.", code.as_u16()));
    }
    if r.content_length().is_some_and(|n| n > MAX_BYTES) {
        return Err("The calendar file is too big.".into());
    }
    let mut buf = Vec::new();
    r.take(MAX_BYTES + 1).read_to_end(&mut buf).map_err(|_| "The calendar took too long to answer.".to_string())?;
    if buf.len() as u64 > MAX_BYTES {
        return Err("The calendar file is too big.".into());
    }
    let text = decode(&buf, &charset);
    // A login or error page can come back as "200 OK": that is not a calendar.
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("This link is not a calendar.".into());
    }
    Ok(text)
}

/// Feed bytes to text: a BOM is dropped; Latin-1 / Windows-1252 feeds are read as such, everything else as UTF-8.
// ponytail: other charsets read as UTF-8 (bad letters become "?"). Upgrade: encoding_rs.
fn decode(buf: &[u8], content_type: &str) -> String {
    let buf = buf.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(buf);
    if content_type.contains("iso-8859-1") || content_type.contains("windows-1252") || content_type.contains("latin1") {
        buf.iter().map(|&b| b as char).collect()
    } else {
        String::from_utf8_lossy(buf).into_owned()
    }
}

/// The calendar's own name (X-WR-CALNAME), cleaned; None when the feed has none.
pub fn feed_name(text: &str) -> Option<String> {
    let line = text.lines().take(60).find_map(|l| l.strip_prefix("X-WR-CALNAME:"))?;
    let n = super::store::clean_name(&line.trim().replace("\\,", ","));
    (!n.trim().is_empty()).then(|| n.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoding_drops_the_bom_and_reads_latin1() {
        assert_eq!(decode(b"\xEF\xBB\xBFBEGIN", "text/calendar"), "BEGIN");
        assert_eq!(decode(b"caf\xE9", "text/calendar; charset=ISO-8859-1".to_ascii_lowercase().as_str()), "caf\u{e9}");
        assert_eq!(decode("caf\u{e9}".as_bytes(), "text/calendar; charset=utf-8"), "caf\u{e9}");
    }

    #[test]
    fn feed_name_is_cleaned() {
        assert_eq!(feed_name("BEGIN:VCALENDAR\r\nX-WR-CALNAME:Work\\, team\r\nEND:VCALENDAR").as_deref(), Some("Work, team"));
        assert_eq!(feed_name("BEGIN:VCALENDAR\nX-WR-CALNAME:   \n").as_deref(), None);
        assert_eq!(feed_name("BEGIN:VCALENDAR\n").as_deref(), None);
        assert_eq!(feed_name(&format!("X-WR-CALNAME:{}", "n".repeat(90))).map(|n| n.len()), Some(40));
    }

    #[test]
    fn private_addresses_are_refused_before_any_request() {
        let http = client(2);
        assert!(fetch(&http, "https://127.0.0.1/a.ics").is_err());
        assert!(fetch(&http, "http://example.com/a.ics").is_err());
    }
}
