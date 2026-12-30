//! Google login in the browser (PKCE + loopback, Desktop-app client). Same flow as spotify/login.rs,
//! but the port is any free one (Google allows every loopback port), and the token call needs the client secret.

use super::{Creds, TokenResp, fail};
use crate::host::{Open, Opener};
use crate::spotify::{
    enc,
    login::{b64url, random},
};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

pub const SCOPE: &str = "https://www.googleapis.com/auth/calendar.events";
const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
    pub state: String,
}

pub fn challenge_of(verifier: &str) -> String {
    b64url(&Sha256::digest(verifier.as_bytes()))
}

pub fn pkce() -> Result<Pkce, String> {
    let verifier = random(48)?;
    Ok(Pkce { challenge: challenge_of(&verifier), verifier, state: random(16)? })
}

/// The consent page address. `access_type=offline` + `prompt=consent`: Google then always sends a refresh token.
pub fn auth_url(client_id: &str, redirect: &str, p: &Pkce) -> String {
    format!(
        "{AUTH}?response_type=code&client_id={}&redirect_uri={}&scope={}&code_challenge_method=S256&code_challenge={}\
         &state={}&access_type=offline&prompt=consent",
        enc(client_id),
        enc(redirect),
        enc(SCOPE),
        p.challenge,
        p.state
    )
}

#[derive(Debug, PartialEq)]
pub enum Callback {
    Code(String),
    Denied(String),
    Ignore,
}

/// Reads the request line of the browser's return trip. Only a reply with our own state counts;
/// the query is percent-decoded (a Google code is "4/0A..." and arrives as "4%2F0A...").
pub fn parse_callback(target: &str, state: &str) -> Callback {
    let Some(query) = target.strip_prefix("/callback?") else { return Callback::Ignore };
    let (mut code, mut st, mut err) = (None, None, None);
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        match &*k {
            "code" => code = Some(v.into_owned()),
            "state" => st = Some(v.into_owned()),
            "error" => err = Some(v.into_owned()),
            _ => {}
        }
    }
    if st.as_deref() != Some(state) {
        return Callback::Ignore;
    }
    match (code, err) {
        (_, Some(e)) => Callback::Denied(e.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect()),
        (Some(c), None) if !c.is_empty() => Callback::Code(c),
        _ => Callback::Ignore,
    }
}

/// Waits (at most 3 minutes) for the browser to come back to the loopback address.
pub fn wait_for_code(listener: TcpListener, state: &str) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(180);
    while Instant::now() < deadline {
        let Ok((mut conn, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(150));
            continue;
        };
        let _ = conn.set_nonblocking(false);
        let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
        let mut buf = [0u8; 4096];
        let n = conn.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]);
        let target = req.lines().next().and_then(|l| l.split(' ').nth(1)).unwrap_or("");
        let result = match parse_callback(target, state) {
            Callback::Ignore => {
                // Not our login reply (a stray request or another program): ignore it and keep waiting.
                let _ = conn.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                continue;
            }
            Callback::Code(c) => Ok(c),
            Callback::Denied(e) => Err(format!("Google login was not allowed ({e}).")),
        };
        let msg = if result.is_ok() {
            crate::lang::tr(
                "Return to Mimi to finish. You can close this tab.",
                "Вернись в Mimi, чтобы закончить. Эту вкладку можно закрыть.",
                "Tamamlamaq üçün Mimi-yə qayıdın. Bu səhifəni bağlaya bilərsiniz.",
            )
        } else {
            crate::lang::tr(
                "Mimi could not connect to Google. Close this tab and try again.",
                "Mimi не удалось подключиться к Google. Закрой вкладку и попробуй ещё раз.",
                "Mimi Google ilə əlaqə qura bilmədi. Səhifəni bağlayın və yenidən cəhd edin.",
            )
        };
        let body = format!(
            "<!doctype html><meta charset=utf-8><title>Mimi</title><body style=\"font-family:sans-serif;background:#141118;color:#F4F1F8;display:grid;place-items:center;height:90vh\"><h2>{msg}</h2>"
        );
        let _ = write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        return result;
    }
    Err("Google login timed out.".into())
}

/// Opens the browser, waits for the consent, trades the code for tokens. Nothing is saved here.
pub async fn run(open: &Opener, http: &reqwest::Client, creds: &Creds) -> Result<TokenResp, String> {
    let p = pkce()?;
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| "Could not open a local port for the login.".to_string())?;
    let redirect = format!("http://127.0.0.1:{}/callback", listener.local_addr().map_err(|e| e.to_string())?.port());
    open(Open::Url(auth_url(&creds.id, &redirect, &p))).map_err(|_| "Could not open the browser.".to_string())?;
    let state = p.state.clone();
    let code = crate::async_runtime::spawn_blocking(move || wait_for_code(listener, &state)).await.map_err(|e| e.to_string())??;
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", redirect.as_str()),
        ("client_id", creds.id.as_str()),
        ("client_secret", creds.secret.as_str()),
        ("code_verifier", p.verifier.as_str()),
    ];
    super::request_token(http, &form).await.map_err(|e| fail(e, creds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc7636_vector() {
        // RFC 7636 Appendix B.
        assert_eq!(challenge_of("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn pkce_is_random_and_url_safe() {
        let (a, b) = (pkce().unwrap(), pkce().unwrap());
        assert_ne!(a.state, b.state);
        assert_ne!(a.verifier, b.verifier);
        assert!(a.verifier.len() >= 43 && a.verifier.len() <= 128);
        assert!(a.state.len() >= 16 && !a.state.contains(['+', '/', '=']));
    }

    #[test]
    fn auth_url_has_what_google_needs() {
        let p = Pkce { verifier: "v".into(), challenge: "CH".into(), state: "ST".into() };
        let u = auth_url("id.apps.googleusercontent.com", "http://127.0.0.1:5555/callback", &p);
        for part in [
            "response_type=code",
            "client_id=id.apps.googleusercontent.com",
            "redirect_uri=http%3A%2F%2F127.0.0.1%3A5555%2Fcallback",
            "scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fcalendar.events",
            "code_challenge=CH",
            "code_challenge_method=S256",
            "state=ST",
            "access_type=offline",
            "prompt=consent",
        ] {
            assert!(u.contains(part), "{part}");
        }
        assert!(u.starts_with("https://accounts.google.com/"));
    }

    #[test]
    fn callback_checks_state_and_decodes() {
        assert_eq!(parse_callback("/callback?code=4%2F0AbC&state=S1", "S1"), Callback::Code("4/0AbC".into()));
        assert_eq!(parse_callback("/callback?code=x&state=OTHER", "S1"), Callback::Ignore);
        assert_eq!(parse_callback("/callback?code=x", "S1"), Callback::Ignore);
        assert_eq!(parse_callback("/other?code=x&state=S1", "S1"), Callback::Ignore);
        assert_eq!(parse_callback("/callback?error=access_denied&state=S1", "S1"), Callback::Denied("access_denied".into()));
        assert_eq!(parse_callback("/callback?error=access_denied&state=BAD", "S1"), Callback::Ignore);
        assert_eq!(parse_callback("/callback?state=S1", "S1"), Callback::Ignore);
    }

    #[test]
    fn loopback_ignores_a_wrong_state_then_takes_the_right_one() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let t = std::thread::spawn(move || wait_for_code(listener, "GOOD"));
        for q in ["/callback?code=evil&state=BAD", "/callback?code=4%2Fabc&state=GOOD"] {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            // One write: wait_for_code reads once, and write! on a socket sends the request in pieces.
            s.write_all(format!("GET {q} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
        }
        assert_eq!(t.join().unwrap(), Ok("4/abc".to_string()));
    }
}
