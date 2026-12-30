//! Google Calendar link ("Full sync", phase 1: log in and create events). The owner brings their own Desktop-app
//! OAuth client (Client ID + secret, free in Google Cloud). Both and the refresh token live in Windows Credential
//! Manager (targets "mimi.google.*"); the access token stays in memory. Scope: calendar.events only.
//! Rust does all the HTTP: the page needs no new CSP or capability.
//!
//! ponytail: while the Google Cloud app is in "Testing" status, Google ends the refresh token after 7 days
//! (invalid_grant -> "Log in again"). Publishing the app removes the limit but needs Google's review.
//! ponytail: Disconnect forgets the tokens here but does not call Google's revoke endpoint
//! (the owner can remove Mimi in their Google account's security page).

pub mod api;
pub mod login;
pub mod read;
pub mod sync;

use crate::ask::cred;
use crate::events::{Emit, send};
use crate::host::{Open, Opener};
use api::{ApiErr, Created, NewEvent};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const T_ID: &str = "mimi.google.client_id";
const T_SECRET: &str = "mimi.google.client_secret";
const T_REFRESH: &str = "mimi.google.refresh_token";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
/// Google says a refresh token can be up to 512 bytes.
const MAX_REFRESH: usize = 600;
const MAX_FIELD: usize = 300;
/// Bumped by Disconnect: a login or refresh that started before it must not store its tokens.
static GEN: AtomicU64 = AtomicU64::new(0);

pub struct Gcal {
    http: reqwest::Client,
    access: Mutex<Option<(String, Instant)>>,
    busy: Mutex<bool>,
    refresh_lock: tokio::sync::Mutex<()>,
}

impl Default for Gcal {
    fn default() -> Self {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).redirect(reqwest::redirect::Policy::none()).https_only(true).build().unwrap_or_default();
        Gcal { http, access: Mutex::new(None), busy: Mutex::new(false), refresh_lock: Default::default() }
    }
}

pub struct Creds {
    pub id: String,
    pub secret: String,
}

#[derive(Deserialize)]
pub struct TokenResp {
    pub access_token: String,
    pub expires_in: u64,
    pub refresh_token: Option<String>,
}

pub enum TokErr {
    /// invalid_grant: the code or the refresh token is no longer good.
    Grant,
    Other(String),
}

/// "off" (no account), "on" (logged in), "expired" (an account is set up but the refresh token is gone: log in again).
#[derive(Clone, Serialize)]
pub struct Status {
    state: &'static str,
}

fn status_now() -> Status {
    let state = if cred::present_at(T_REFRESH) {
        "on"
    } else if cred::present_at(T_ID) && cred::present_at(T_SECRET) {
        "expired"
    } else {
        "off"
    };
    Status { state }
}

/// The one Google session of this process (the app managed it as Tauri state).
pub fn gcal() -> &'static Gcal {
    static GCAL: LazyLock<Gcal> = LazyLock::new(Gcal::default);
    &GCAL
}

/// "off", "on" or "expired" (see Status). The calendar reader picks its source from this.
pub fn state() -> &'static str {
    status_now().state
}

fn announce(emit: &Emit) {
    announce_status(emit, &status_now());
}

fn announce_status(emit: &Emit, status: &Status) {
    send(emit, "gcal-status", status);
}

fn saved_creds() -> Option<Creds> {
    Some(Creds { id: cred::get_at(T_ID, MAX_FIELD)?, secret: cred::get_at(T_SECRET, MAX_FIELD)? })
}

/// Turns a token error into a message without any secret in it.
fn fail(e: TokErr, c: &Creds) -> String {
    match e {
        TokErr::Grant => "Google refused the login (invalid_grant).".to_string(),
        TokErr::Other(m) => api::redact(&m, &[&c.id, &c.secret]),
    }
}

/// Only the "error" word of Google's answer is used (a-z and _ only), never the body text.
pub async fn request_token(http: &reqwest::Client, form: &[(&str, &str)]) -> Result<TokenResp, TokErr> {
    let r = http.post(TOKEN_URL).form(form).send().await.map_err(|_| TokErr::Other("Could not reach Google.".into()))?;
    let status = r.status();
    let body = api::capped(r).await.map_err(|_| TokErr::Other("Google sent too much data.".into()))?;
    if !status.is_success() {
        let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
        let code: String = v["error"].as_str().unwrap_or("").chars().filter(|c| c.is_ascii_lowercase() || *c == '_').take(40).collect();
        return Err(if code == "invalid_grant" { TokErr::Grant } else { TokErr::Other(format!("Google refused the login ({}).", if code.is_empty() { status.as_u16().to_string() } else { code })) });
    }
    serde_json::from_str(&body).map_err(|_| TokErr::Other("Google sent an unreadable answer.".into()))
}

fn remember(g: &Gcal, tok: &TokenResp) {
    *g.access.lock().unwrap() = Some((tok.access_token.clone(), Instant::now() + Duration::from_secs(tok.expires_in)));
}

/// A valid access token; refreshes it when it is about to expire.
async fn token(emit: &Emit, g: &Gcal) -> Result<String, String> {
    let cached = || g.access.lock().unwrap().clone().filter(|(_, exp)| Instant::now() + Duration::from_secs(60) < *exp).map(|(t, _)| t);
    if let Some(t) = cached() {
        return Ok(t);
    }
    let epoch = GEN.load(Ordering::SeqCst);
    let _guard = g.refresh_lock.lock().await;
    if let Some(t) = cached() {
        return Ok(t); // another call refreshed while this one waited
    }
    let (Some(c), Some(refresh)) = (saved_creds(), cred::get_at(T_REFRESH, MAX_REFRESH)) else { return Err("Log in to Google first.".into()) };
    let form = [("grant_type", "refresh_token"), ("refresh_token", refresh.as_str()), ("client_id", c.id.as_str()), ("client_secret", c.secret.as_str())];
    match request_token(&g.http, &form).await {
        Ok(_) if GEN.load(Ordering::SeqCst) != epoch => Err("Google login was removed. Log in again.".into()),
        Ok(tok) => {
            remember(g, &tok);
            Ok(tok.access_token)
        }
        Err(TokErr::Grant) => {
            // Expired (7 days in Testing status) or removed by the owner: keep the client, drop the token.
            if GEN.load(Ordering::SeqCst) == epoch {
                *g.access.lock().unwrap() = None;
                let _ = cred::clear_at(T_REFRESH);
                announce(emit);
                crate::calendar::refresh(); // the source changes to iCal or to nothing: stale alarms clear
            }
            Err("Google login expired. Log in again.".into())
        }
        Err(e) => Err(fail(e, &c)),
    }
}
pub fn gcal_status() -> Status {
    status_now()
}

/// Drops the tokens and the client. false: Windows kept at least one of them.
fn forget_tokens() -> bool {
    GEN.fetch_add(1, Ordering::SeqCst);
    // Every entry is tried, also after one that failed.
    let failed = [T_REFRESH, T_SECRET, T_ID].iter().filter(|t| cred::clear_at(t).is_err()).count();
    *gcal().access.lock().unwrap() = None;
    failed == 0
}

fn gcal_forget(emit: &Emit) -> Result<(), String> {
    let gone = forget_tokens();
    announce(emit);
    crate::calendar::api_logged_out(); // only an explicit logout removes the Google events and alarms
    crate::calendar::refresh(); // the source may change to iCal or to nothing
    if gone { Ok(()) } else { Err("Windows could not remove the Google login.".into()) }
}

/// Forgets the account on this PC (client, secret and token).
pub fn gcal_logout(emit: &Emit) -> Result<(), String> {
    gcal_forget(emit)
}
/// Opens one of the three Google Cloud pages of the setup panel (fixed addresses, picked by number).
pub fn gcal_open_page(open: &Opener, step: u8) -> Result<(), String> {
    let url = match step {
        1 => "https://console.cloud.google.com/apis/library/calendar-json.googleapis.com",
        2 => "https://console.cloud.google.com/apis/credentials/consent",
        3 => "https://console.cloud.google.com/apis/credentials",
        _ => return Err("Unknown step.".into()),
    };
    open(Open::Url(url.into())).map_err(|_| "Could not open the browser.".to_string())
}

/// Opens a saved event in the browser, only if it is a Google calendar address.
pub fn gcal_open_link(open: &Opener, url: String) -> Result<(), String> {
    if !api::link_ok(&url) {
        return Err("That address is not a Google Calendar page.".into());
    }
    open(Open::Url(url)).map_err(|_| "Could not open the browser.".to_string())
}

fn clean_field(v: Option<String>, what: &str, ok: impl Fn(&str) -> bool) -> Result<Option<String>, String> {
    match v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.len() <= MAX_FIELD && s.bytes().all(|b| (0x21..=0x7e).contains(&b)) && ok(&s) => Ok(Some(s)),
        Some(_) => Err(format!("That {what} looks wrong. Copy it again from Google Cloud.")),
    }
}

/// Logs in. `id` and `secret` come from the setup panel; empty means "use the saved one" (log in again).
/// They are saved only after Google accepted the login, so a failed try leaves nothing behind.
pub async fn gcal_login(emit: &Emit, open: &Opener, id: Option<String>, secret: Option<String>) -> Result<(), String> {
    let id = clean_field(id, "Client ID", |s| s.ends_with(".apps.googleusercontent.com"))?;
    let secret = clean_field(secret, "secret", |s| s.len() >= 8)?;
    let saved = saved_creds();
    let c = Creds {
        id: id.or(saved.as_ref().map(|s| s.id.clone())).ok_or("Paste the Client ID and the secret first.")?,
        secret: secret.or(saved.map(|s| s.secret)).ok_or("Paste the Client ID and the secret first.")?,
    };
    let g = gcal();
    {
        let mut busy = g.busy.lock().unwrap();
        if *busy {
            return Err("Login is already open in your browser.".into());
        }
        *busy = true;
    }
    let epoch = GEN.load(Ordering::SeqCst);
    let res = login::run(open, &g.http, &c).await;
    *g.busy.lock().unwrap() = false;
    let tok = res?;
    if GEN.load(Ordering::SeqCst) != epoch {
        return Err("Google login was removed. Log in again.".into());
    }
    let refresh = tok.refresh_token.clone().ok_or("Google sent no refresh token. Try again.")?;
    let saved_ok = cred::set_at(T_ID, &c.id, MAX_FIELD).and_then(|_| cred::set_at(T_SECRET, &c.secret, MAX_FIELD)).and_then(|_| cred::set_at(T_REFRESH, &refresh, MAX_REFRESH));
    if saved_ok.is_err() {
        let _ = gcal_forget(emit);
        return Err("Windows could not save the Google login.".into());
    }
    remember(g, &tok);
    announce(emit);
    crate::calendar::refresh();
    Ok(())
}

pub async fn gcal_create(emit: &Emit, event: NewEvent) -> Result<Created, String> {
    api::validate(&event, chrono::Utc::now().timestamp_millis())?;
    let g = gcal();
    // One id for the event and for its Meet request: a repeated try then changes nothing twice.
    let mut event = event;
    let id = match event.id.take().filter(|i| sync::id_ok(i)) {
        Some(id) => id,
        None => api::new_event_id()?,
    };
    event.id = Some(id.clone());
    let mut tok = token(emit, g).await?;
    for attempt in 0..2 {
        match api::create(&g.http, &tok, &event, &id).await {
            Ok(c) => {
                crate::calendar::refresh(); // the new meeting shows up in the alarms at once
                return Ok(c);
            }
            Err(ApiErr::Unauthorized) if attempt == 0 => {
                *g.access.lock().unwrap() = None; // refused early: refresh once and try again
                tok = token(emit, g).await?;
            }
            Err(ApiErr::Unauthorized) => return Err("Google refused the login. Log in again.".into()),
            Err(ApiErr::Other(m)) => return Err(api::redact(&m, &[&tok])),
        }
    }
    Err("Google refused the login. Log in again.".into())
}

/// The next meetings of the main calendar (blocking callers: use crate::async_runtime::block_on). Errors carry no secret.
pub async fn list_events(emit: &Emit) -> Result<Vec<crate::calendar::CalEvent>, String> {
    let g = gcal();
    let mut tok = token(emit, g).await?;
    for attempt in 0..2 {
        match read::list(&g.http, &tok, chrono::Utc::now().timestamp_millis()).await {
            Ok(ev) => return Ok(ev),
            Err(ApiErr::Unauthorized) if attempt == 0 => {
                *g.access.lock().unwrap() = None;
                tok = token(emit, g).await?;
            }
            Err(ApiErr::Unauthorized) => break,
            Err(ApiErr::Other(m)) => return Err(api::redact(&m, &[&tok])),
        }
    }
    Err("Google refused the login. Log in again.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_gcal_status() {
        let (emit, seen) = crate::events::recorder();
        announce_status(&emit, &Status { state: "off" }); // never announce(): it reads the Credential Manager
        assert_eq!(seen(), ["gcal-status {\"state\":\"off\"}"]);
    }

    #[test]
    fn only_fixed_pages_and_calendar_links_open() {
        let (open, asked) = crate::host::recorder();
        assert_eq!(gcal_open_page(&open, 4), Err("Unknown step.".into()));
        assert!(gcal_open_link(&open, "https://evil.example/calendar".into()).is_err());
        assert!(asked().is_empty());
        gcal_open_page(&open, 1).unwrap();
        gcal_open_link(&open, "https://www.google.com/calendar/event?eid=a".into()).unwrap();
        assert_eq!(asked(), ["https://console.cloud.google.com/apis/library/calendar-json.googleapis.com", "https://www.google.com/calendar/event?eid=a"].map(|u| Open::Url(u.into())));
    }

    /// In the store in memory (cfg(test)): no real login is read or removed.
    #[test]
    fn forget_removes_the_login_and_bumps_the_generation() {
        for t in [T_ID, T_SECRET, T_REFRESH] {
            cred::set_at(t, "made-up-value", MAX_REFRESH).unwrap();
        }
        let before = GEN.load(Ordering::SeqCst);
        assert!(forget_tokens());
        assert_ne!(GEN.load(Ordering::SeqCst), before);
        assert!([T_ID, T_SECRET, T_REFRESH].iter().all(|t| !cred::present_at(t)));
    }
}
