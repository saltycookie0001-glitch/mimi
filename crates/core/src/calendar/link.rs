//! Calendar link matcher: normalizes a pasted or copied address and names its provider.
//! Strict rules: https only (webcal:// becomes https://), exact host names, no user name, no port.
//! "Other" takes any public https address, so it is for manual paste only (the clipboard watcher never uses it).

use reqwest::Url;

/// Longest address kept (Credential Manager holds up to 2560 bytes).
pub const MAX_LEN: usize = 2048;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provider {
    Google,
    Outlook,
    Icloud,
    Fastmail,
    Proton,
    Other,
}

impl Provider {
    pub fn key(self) -> &'static str {
        match self {
            Provider::Google => "google",
            Provider::Outlook => "outlook",
            Provider::Icloud => "icloud",
            Provider::Fastmail => "fastmail",
            Provider::Proton => "proton",
            Provider::Other => "other",
        }
    }

    /// The page's choice list also has "outlook_work" (the same links, another settings page).
    pub fn from_key(k: &str) -> Option<Provider> {
        Some(match k {
            "google" => Provider::Google,
            "outlook" | "outlook_work" => Provider::Outlook,
            "icloud" => Provider::Icloud,
            "fastmail" => Provider::Fastmail,
            "proton" => Provider::Proton,
            "other" => Provider::Other,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Provider::Google => "Google",
            Provider::Outlook => "Outlook",
            Provider::Icloud => "iCloud",
            Provider::Fastmail => "Fastmail",
            Provider::Proton => "Proton",
            Provider::Other => "Calendar",
        }
    }

    /// The settings page that the "Open settings" button opens (a fixed list: the page never sends an address).
    pub fn settings_url(key: &str) -> Option<&'static str> {
        Some(match key {
            "google" => "https://calendar.google.com/calendar/r/settings",
            "outlook" => "https://outlook.live.com/calendar/0/options/calendar/SharedCalendars",
            "outlook_work" => "https://outlook.office.com/calendar/options/calendar/SharedCalendars",
            "icloud" => "https://www.icloud.com/calendar",
            "fastmail" => "https://app.fastmail.com/settings/calendars",
            "proton" => "https://calendar.proton.me",
            _ => return None,
        })
    }
}

#[derive(Debug, PartialEq)]
pub enum LinkError {
    Empty,
    TooLong,
    NotHttps,
    Invalid,
    PublicGoogle,
}

impl LinkError {
    /// English text for the page (i18n/errors.ts maps it to Russian).
    pub fn message(&self) -> &'static str {
        match self {
            LinkError::Empty => "Paste the calendar link first.",
            LinkError::TooLong => "That link is too long.",
            LinkError::NotHttps => "The link must start with https:// or webcal://.",
            LinkError::Invalid => "That does not look like a calendar link.",
            LinkError::PublicGoogle => "This is the public link. Copy \"Secret address in iCal format\" instead.",
        }
    }
}

/// An accepted address: the provider and the normalized https address (secret: never log or show it).
#[derive(Debug)]
pub struct Link {
    pub provider: Provider,
    pub url: String,
}

fn hex32(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn full(s: &&str) -> bool {
    !s.is_empty()
}

/// The path of a link at a known host: Some(provider) when it has the provider's shape.
fn by_path(host: &str, seg: &[&str]) -> Result<Option<Provider>, LinkError> {
    Ok(match (host, seg) {
        ("calendar.google.com", ["calendar", "ical", id, "public", "basic.ics"]) if full(id) => return Err(LinkError::PublicGoogle),
        ("calendar.google.com", ["calendar", "ical", id, key, "basic.ics"]) if full(id) && key.strip_prefix("private-").is_some_and(hex32) => Some(Provider::Google),
        ("outlook.live.com" | "outlook.office365.com" | "outlook.office.com", ["owa", "calendar", x, y, "calendar.ics"]) if full(x) && full(y) => Some(Provider::Outlook),
        ("user.fm", ["calendar" | "freebusy", token, name]) if token.strip_prefix("v1-").is_some_and(|t| !t.is_empty()) && name.len() > 4 && name.ends_with(".ics") => Some(Provider::Fastmail),
        ("calendar.proton.me", ["api", "calendar", "v1", "url", rest @ .., last]) if !rest.is_empty() && last.ends_with("calendar.ics") => Some(Provider::Proton),
        (h, ["published", "2", token]) if full(token) && icloud_host(h) => Some(Provider::Icloud),
        _ => None,
    })
}

/// p<digits>-caldav.icloud.com
fn icloud_host(h: &str) -> bool {
    h.strip_prefix('p').and_then(|r| r.strip_suffix("-caldav.icloud.com")).is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

pub fn parse(raw: &str) -> Result<Link, LinkError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(LinkError::Empty);
    }
    if raw.len() > MAX_LEN {
        return Err(LinkError::TooLong);
    }
    if !raw.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return Err(LinkError::Invalid); // spaces, line breaks and non-ASCII letters never belong in a calendar address
    }
    let fixed;
    let text = match raw.get(..9) {
        Some(p) if p.eq_ignore_ascii_case("webcal://") => {
            fixed = format!("https://{}", &raw[9..]);
            fixed.as_str()
        }
        _ => raw,
    };
    let u = Url::parse(text).map_err(|_| LinkError::Invalid)?;
    if u.scheme() != "https" {
        return Err(if u.scheme() == "http" || u.scheme() == "file" || u.scheme() == "ftp" { LinkError::NotHttps } else { LinkError::Invalid });
    }
    let Some(url::Host::Domain(host)) = u.host() else { return Err(LinkError::Invalid) }; // a calendar host has a name
    if !u.username().is_empty() || u.password().is_some() || u.port().is_some() || u.fragment().is_some() {
        return Err(LinkError::Invalid);
    }
    let seg: Vec<&str> = u.path_segments().map(|s| s.collect()).unwrap_or_default();
    let provider = match by_path(host, &seg)? {
        Some(p) => p,
        None if super::public_host(&u) => Provider::Other,
        None => return Err(LinkError::Invalid),
    };
    let url = u.to_string();
    if url.len() > MAX_LEN {
        return Err(LinkError::TooLong);
    }
    Ok(Link { provider, url })
}

/// The host only: no part of the secret is shown.
pub fn mask(url: &str) -> String {
    Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default()
}

/// For the one-time move of an address saved by an old version: anything the old check accepted stays usable as "Other"
/// (a port, an IP host or a fragment is refused for new links, but an old working link must not be lost).
pub fn parse_legacy(raw: &str) -> Result<Link, LinkError> {
    parse(raw).or_else(|e| {
        let u = raw.trim();
        let ok = u.starts_with("https://")
            && u.len() < 600
            && (u.contains("/ical/") || u.ends_with(".ics"))
            && u.bytes().all(|b| (0x21..=0x7e).contains(&b))
            && Url::parse(u).is_ok_and(|p| super::public_host(&p));
        if ok { Ok(Link { provider: Provider::Other, url: u.to_string() }) } else { Err(e) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: &str = "https://calendar.google.com/calendar/ical/me%40example.com/private-0123456789abcdef0123456789abcdef/basic.ics";
    const O: &str = "https://outlook.live.com/owa/calendar/aaa-1/bbb-2/calendar.ics";
    const I: &str = "https://p12-caldav.icloud.com/published/2/AbCdEf123";
    const F: &str = "https://user.fm/calendar/v1-abc123/Work.ics";
    const P: &str = "https://calendar.proton.me/api/calendar/v1/url/ID123/calendar.ics?CacheKey=k&PassphraseKey=p";

    fn p(s: &str) -> Provider {
        parse(s).unwrap_or_else(|e| panic!("{e:?}")).provider
    }

    #[test]
    fn each_provider_is_recognised() {
        assert_eq!(p(G), Provider::Google);
        assert_eq!(p(O), Provider::Outlook);
        assert_eq!(p("https://outlook.office365.com/owa/calendar/a/b/calendar.ics"), Provider::Outlook);
        assert_eq!(p("https://outlook.office.com/owa/calendar/a/b/calendar.ics"), Provider::Outlook);
        assert_eq!(p(I), Provider::Icloud);
        assert_eq!(p(F), Provider::Fastmail);
        assert_eq!(p("https://user.fm/freebusy/v1-abc/x.ics"), Provider::Fastmail);
        assert_eq!(p(P), Provider::Proton);
        assert_eq!(p("https://example.com/cal/feed.ics"), Provider::Other);
    }

    #[test]
    fn webcal_becomes_https() {
        assert_eq!(parse("webcal://p12-caldav.icloud.com/published/2/AbCdEf123").unwrap().url, I);
        assert_eq!(p("WEBCAL://p7-caldav.icloud.com/published/2/x"), Provider::Icloud);
        assert_eq!(p(&format!("  {O}\n")), Provider::Outlook); // copy often adds a line break
    }

    #[test]
    fn public_google_link_has_its_own_hint() {
        let e = parse("https://calendar.google.com/calendar/ical/me%40example.com/public/basic.ics").unwrap_err();
        assert_eq!(e, LinkError::PublicGoogle);
        assert!(e.message().contains("public link"));
    }

    #[test]
    fn near_misses_are_not_the_provider() {
        // Wrong host, host tricks, wrong path: none is a provider link. A public https address is "Other" at most.
        for s in [
            "https://calendar.google.com.evil.com/calendar/ical/x/private-0123456789abcdef0123456789abcdef/basic.ics",
            "https://evil.com/calendar.google.com/calendar/ical/x/private-0123456789abcdef0123456789abcdef/basic.ics",
            "https://outlook.live.com.evil.com/owa/calendar/a/b/calendar.ics",
            "https://p12-caldav.icloud.com.evil.com/published/2/x",
            "https://pX-caldav.icloud.com/published/2/x",
            "https://user.fm/calendar/abc/x.ics",
            "https://calendar.google.com/calendar/ical/x/private-0123/basic.ics",                             // short key
            "https://calendar.google.com/calendar/ical/x/private-0123456789abcdef0123456789abcdeg/basic.ics", // not hex
            "https://calendar.proton.me/other/calendar.ics",
        ] {
            assert_eq!(p(s), Provider::Other, "{s}");
        }
    }

    #[test]
    fn unsafe_addresses_are_refused() {
        for s in [
            "",
            "   ",
            "http://example.com/a.ics",
            "ftp://example.com/a.ics",
            "file:///C:/a.ics",
            "javascript:alert(1)",
            "example.com/a.ics",
            "https://user:pw@example.com/a.ics",
            "https://calendar.google.com@evil.local/a.ics",
            "https://example.com:8443/a.ics",
            "https://127.0.0.1/a.ics",
            "https://[::1]/a.ics",
            "https://localhost/a.ics",
            "https://intranet/a.ics",
            "https://nas.local/a.ics",
            "https://exa mple.com/a.ics",
            "https://example.com/a.ics#x",
            "https://пример.рф/a.ics",
        ] {
            assert!(parse(s).is_err(), "{s:?} must be refused");
        }
        assert_eq!(parse("http://example.com/a.ics").unwrap_err(), LinkError::NotHttps);
        assert_eq!(parse("").unwrap_err(), LinkError::Empty);
    }

    #[test]
    fn too_long_is_refused() {
        let long = format!("https://example.com/{}", "a".repeat(MAX_LEN));
        assert_eq!(parse(&long).unwrap_err(), LinkError::TooLong);
        let edge = format!("https://example.com/{}", "a".repeat(MAX_LEN - 20));
        assert!(parse(&edge).is_ok());
    }

    #[test]
    fn old_links_with_a_port_or_ip_host_still_migrate() {
        assert!(parse("https://8.8.8.8/cal/a.ics").is_err());
        assert_eq!(parse_legacy("https://8.8.8.8/cal/a.ics").unwrap().provider, Provider::Other);
        assert_eq!(parse_legacy("https://example.com:8443/x/ical/abc").unwrap().provider, Provider::Other);
        assert!(parse_legacy("https://example.com/ical/a#x").is_ok());
        for bad in ["http://example.com/a.ics", "https://127.0.0.1/a.ics", "https://example.com:8443/page", "https://exa mple.com/a.ics"] {
            assert!(parse_legacy(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn mask_shows_the_host_only() {
        assert_eq!(mask(I), "p12-caldav.icloud.com");
        assert_eq!(mask(G), "calendar.google.com");
        assert!(!mask(P).contains("Key"));
    }

    #[test]
    fn provider_keys() {
        for k in ["google", "outlook", "outlook_work", "icloud", "fastmail", "proton", "other"] {
            assert!(Provider::from_key(k).is_some(), "{k}");
        }
        assert!(Provider::from_key("x").is_none());
        for k in ["google", "outlook", "outlook_work", "icloud", "fastmail", "proton"] {
            assert!(Provider::settings_url(k).is_some_and(|u| u.starts_with("https://")), "{k}");
        }
        assert!(Provider::settings_url("other").is_none());
    }
}
