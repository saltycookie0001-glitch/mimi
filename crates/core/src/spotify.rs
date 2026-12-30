//! Spotify Web API link. The owner signs in once in the browser (PKCE, no client secret),
//! Mimi keeps the refresh token, and the UI calls `/me/...` endpoints through `spotify_api`.

pub mod login;
mod store;

use crate::datafile::{self, Fail};
use crate::events::{Emit, send};
use crate::host::{Open, Opener};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

// ponytail: the refresh token sits in a plain JSON file in %APPDATA%\com.mimi.island.
// Upgrade path: move it to Windows Credential Manager when Mimi gets a settings screen.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Config {
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    refresh_token: String,
}

#[derive(Default)]
pub struct Spotify {
    http: reqwest::Client,
    access: Mutex<Option<(String, Instant)>>,
    login_busy: Mutex<bool>,
    /// Spotify rotates refresh tokens, so only one refresh may run at a time.
    refresh_lock: tokio::sync::Mutex<()>,
}

/// The longest one request may take. `refresh_lock` is held over a request, so this also bounds the lock.
const HTTP_LIMIT: Duration = Duration::from_secs(20);

fn client(limit: Duration) -> reqwest::Client {
    reqwest::Client::builder().connect_timeout(limit.min(Duration::from_secs(10))).timeout(limit).build().unwrap_or_default()
}

/// The one Spotify session of this process (the app managed it as Tauri state).
fn session() -> &'static Spotify {
    static SPOTIFY: LazyLock<Spotify> = LazyLock::new(|| Spotify { http: client(HTTP_LIMIT), ..Spotify::default() });
    &SPOTIFY
}

/// The config folder and the event callback (the app had both in its AppHandle).
static HOST: OnceLock<(PathBuf, Emit)> = OnceLock::new();

pub fn init(config_dir: &Path, emit: &Emit) {
    let _ = HOST.set((config_dir.to_path_buf(), emit.clone()));
}

fn emit<T: Serialize + ?Sized>(name: &str, payload: &T) {
    if let Some((_, e)) = HOST.get() {
        send(e, name, payload);
    }
}

#[derive(Clone, Serialize)]
pub struct Status {
    configured: bool,
    connected: bool,
}

#[derive(Deserialize)]
struct TokenResp {
    access_token: String,
    expires_in: u64,
    refresh_token: Option<String>,
}

fn config_path() -> Option<PathBuf> {
    HOST.get().map(|(d, _)| d.join("spotify.json"))
}

/// "spotify-save": the login is only in memory (false) or in the file again (true). Sent on a change.
fn say_save() {
    static SAID: Mutex<bool> = Mutex::new(false);
    let mut failed = SAID.lock().unwrap_or_else(|e| e.into_inner());
    // Read under this lock: an older "ok" can not hide a newer failure.
    if *failed != file_store().waiting() {
        *failed = !*failed;
        emit("spotify-save", &serde_json::json!({ "ok": !*failed }));
    }
}

/// A token that the file did not take waits here (store.rs).
fn file_store() -> &'static Arc<store::Store> {
    static STORE: LazyLock<Arc<store::Store>> = LazyLock::new(Default::default);
    &STORE
}

/// Call at exit: writes a token that the file did not take yet. False: it is still only in memory and the next start
/// needs a new login.
pub fn flush_pending(limit: Duration) -> bool {
    config_path().is_none_or(|p| file_store().flush_within(&p, limit))
}

fn load() -> Result<Config, String> {
    let Some(p) = config_path() else { return Ok(Config::default()) };
    let cfg = file_store().load(&p);
    say_save(); // a load writes a waiting login when it can
    cfg
}

/// The owner's change. Err: it is in force, but only in memory until the file takes it.
fn save(cfg: &Config) -> Result<(), String> {
    let p = config_path().ok_or("no config folder")?;
    let done = file_store().replace(&p, cfg);
    say_save();
    if done.is_err() {
        file_store().retry_later(p, say_save);
    }
    done
}

fn status_of(cfg: &Config) -> Status {
    Status { configured: !cfg.client_id.trim().is_empty(), connected: !cfg.refresh_token.is_empty() }
}

pub fn is_connected() -> bool {
    load().is_ok_and(|c| !c.refresh_token.is_empty())
}

pub fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn spotify_status() -> Status {
    let cfg = load();
    if cfg.is_err() {
        watch_held();
    }
    status_of(&cfg.unwrap_or_default())
}

/// A held file reads as "not connected": this sends "spotify-status" when it is free.
fn watch_held() {
    /// One watcher at a time.
    static WATCHING: AtomicBool = AtomicBool::new(false);
    let Some(p) = config_path() else { return };
    let held = move || matches!(datafile::read::<Config>(&p), Err(Fail::Held(_)));
    if !held() || WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        while held() {
            std::thread::sleep(Duration::from_secs(2));
        }
        WATCHING.store(false, Ordering::SeqCst);
        emit("spotify-status", &spotify_status());
    });
}

/// Saves the Client ID from the setup panel (spotify-setup.ts). Not a secret: PKCE needs no client secret.
pub fn spotify_set_client(id: String) -> Result<(), String> {
    let id = id.trim();
    if id.len() != 32 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("A Client ID has 32 letters and numbers. Copy it again from the Spotify app page.".into());
    }
    let mut cfg = load()?;
    if cfg.client_id != id {
        cfg.client_id = id.to_string();
        cfg.refresh_token.clear(); // a new app needs a new login
    }
    // A file that is held keeps the new ID waiting in memory: the login that follows uses it.
    let _ = save(&cfg);
    if cfg.refresh_token.is_empty() {
        *session().access.lock().unwrap() = None; // after the change is counted: a running refresh cannot put one back
    }
    emit("spotify-status", &status_of(&cfg));
    Ok(())
}

/// Opens the Spotify developer dashboard (a fixed address) in the browser.
pub fn spotify_dashboard(open: &Opener) -> Result<(), String> {
    open(Open::Url("https://developer.spotify.com/dashboard".into()))
}

/// The Spotify web player. A fixed address: the page cannot pass its own (the command has no argument).
pub const WEB_PLAYER_URL: &str = "https://open.spotify.com/";

/// "Open in browser": opens the web player in the default browser. Mimi's normal player then controls it through the Windows media session.
pub fn spotify_web_open(open: &Opener) -> Result<(), String> {
    open(Open::Url(WEB_PLAYER_URL.into())).map_err(|_| "Could not open the browser.".to_string())
}

pub async fn spotify_login(open: &Opener) -> Result<(), String> {
    connect(open).await
}

/// Opens the Spotify login in the browser and waits for the owner to allow Mimi.
pub async fn connect(open: &Opener) -> Result<(), String> {
    let sp = session();
    {
        let mut busy = sp.login_busy.lock().unwrap();
        if *busy {
            return Err("Login is already open in your browser.".into());
        }
        *busy = true;
    }
    let res = login::login(open, sp).await;
    *sp.login_busy.lock().unwrap() = false;
    if let Ok(cfg) = load() {
        emit("spotify-status", &status_of(&cfg));
    }
    res
}

async fn request_token(sp: &Spotify, form: &[(&str, &str)]) -> Result<TokenResp, String> {
    let r = sp.http.post("https://accounts.spotify.com/api/token").form(form).send().await.map_err(|e| e.to_string())?;
    if !r.status().is_success() {
        let code = r.status().as_u16();
        let text = r.text().await.unwrap_or_default();
        return Err(format!("token {code}: {text}"));
    }
    r.json::<TokenResp>().await.map_err(|e| e.to_string())
}

/// Takes the answer of a refresh (store.rs); the content, or None when the owner changed the login meanwhile.
fn refreshed(mark: u64, before: Config, token: String) -> Option<Config> {
    let p = config_path()?;
    let (cfg, saved) = file_store().refreshed(&p, mark, before, token)?;
    say_save();
    if saved.is_err() {
        file_store().retry_later(p, say_save);
    }
    Some(cfg)
}

/// Keeps the access token of a refresh for the next requests, unless the owner signed out or changed the login since
/// `mark` (also when the answer had no new refresh token to show it).
fn keep_access(store: &store::Store, sp: &Spotify, mark: u64, token: String, expires_in: u64) -> Result<String, String> {
    let kept = store.unchanged(mark, || *sp.access.lock().unwrap() = Some((token.clone(), Instant::now() + Duration::from_secs(expires_in))));
    kept.map(|()| token).ok_or_else(|| "Spotify is not connected.".to_string())
}

/// A valid access token; refreshes it when it is about to expire.
async fn token(sp: &Spotify) -> Result<String, String> {
    let cached = || sp.access.lock().unwrap().clone().filter(|(_, exp)| Instant::now() + Duration::from_secs(60) < *exp).map(|(t, _)| t);
    if let Some(t) = cached() {
        return Ok(t);
    }
    let _guard = sp.refresh_lock.lock().await;
    // Another call may have refreshed while this one waited for the lock.
    if let Some(t) = cached() {
        return Ok(t);
    }
    let mark = file_store().mark();
    let cfg = load()?;
    if cfg.refresh_token.is_empty() {
        return Err("Spotify is not connected.".into());
    }
    let form = [("grant_type", "refresh_token"), ("refresh_token", cfg.refresh_token.as_str()), ("client_id", cfg.client_id.trim())];
    let tok = match request_token(sp, &form).await {
        Ok(t) => t,
        Err(e) if e.starts_with("token 400") && e.contains("invalid_grant") => {
            // The owner removed access or the token expired: ask for a new login.
            if let Some(dead) = refreshed(mark, cfg, String::new()) {
                emit("spotify-status", &status_of(&dead));
            }
            return Err("Spotify login expired. Connect again.".into());
        }
        Err(e) => return Err(e),
    };
    if let Some(rt) = tok.refresh_token {
        // A logout or a new login while the request ran wins.
        if refreshed(mark, cfg, rt).is_none() {
            return Err("Spotify is not connected.".into());
        }
    }
    keep_access(file_store(), sp, mark, tok.access_token, tok.expires_in)
}

pub fn spotify_logout() -> Result<(), String> {
    logout()
}

pub fn logout() -> Result<(), String> {
    let sp = session();
    let mut cfg = load()?;
    cfg.refresh_token.clear();
    let saved = save(&cfg);
    *sp.access.lock().unwrap() = None;
    emit("spotify-status", &status_of(&cfg));
    saved
}

/// The full API address for `path`, only under https://api.spotify.com/v1/me/.
/// Security: check the URL as the HTTP client will send it. A raw-string check is not enough:
/// the URL parser drops tabs and newlines, so "/me/.\t./x" would become "/x" (audit 2026-12-16).
fn api_url(path: &str) -> Result<reqwest::Url, String> {
    if path.chars().any(|c| c.is_control() || c == '\\') || path.contains('%') || path.contains('#') {
        return Err("bad path".into());
    }
    let url = reqwest::Url::parse(&format!("https://api.spotify.com/v1{path}")).map_err(|_| "bad path")?;
    if url.host_str() != Some("api.spotify.com") || !url.path().starts_with("/v1/me/") || url.path().contains("..") {
        return Err("bad path".into());
    }
    Ok(url)
}

/// Calls a Spotify Web API endpoint under /v1/me/. Returns null for empty replies.
pub async fn spotify_api(method: String, path: String, body: Option<Value>) -> Result<Value, String> {
    let sp = session();
    let url = api_url(&path)?;
    let m = match method.as_str() {
        "GET" => reqwest::Method::GET,
        "PUT" => reqwest::Method::PUT,
        "POST" => reqwest::Method::POST,
        "DELETE" => reqwest::Method::DELETE,
        _ => return Err("bad method".into()),
    };
    for attempt in 0..2 {
        let tok = token(sp).await?;
        let mut rq = sp.http.request(m.clone(), url.clone()).bearer_auth(tok);
        rq = match &body {
            Some(b) => rq.json(b),
            None if m != reqwest::Method::GET => rq.header("Content-Length", "0"),
            None => rq,
        };
        let r = rq.send().await.map_err(|e| e.to_string())?;
        let st = r.status();
        if st == reqwest::StatusCode::UNAUTHORIZED && attempt == 0 {
            *sp.access.lock().unwrap() = None;
            continue;
        }
        let text = r.text().await.unwrap_or_default();
        if !st.is_success() {
            let msg = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["error"]["message"].as_str().map(String::from)).unwrap_or_else(|| format!("Spotify error {}", st.as_u16()));
            return Err(msg);
        }
        return Ok(serde_json::from_str(&text).unwrap_or(Value::Null));
    }
    Err("Spotify login failed.".into())
}

#[cfg(test)]
mod tests {
    use super::{Config, Spotify, WEB_PLAYER_URL, api_url, client, keep_access, store};

    #[test]
    fn a_sign_out_during_a_refresh_leaves_no_access_token() {
        let dir = std::env::temp_dir().join(format!("mimi-spotify-access-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (files, sp) = (store::Store::default(), Spotify::default());
        let mark = files.mark();
        assert_eq!(keep_access(&files, &sp, mark, "fake-access".into(), 3600), Ok("fake-access".into()));
        assert!(sp.access.lock().unwrap().is_some());
        // The owner signs out while the request runs; the answer has no new refresh token.
        files.replace(&dir.join("spotify.json"), &Config::default()).unwrap();
        *sp.access.lock().unwrap() = None;
        assert!(keep_access(&files, &sp, mark, "fake-access".into(), 3600).is_err());
        assert!(sp.access.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_server_that_never_answers_ends_the_request() {
        // The system accepts the connection; nothing ever reads or answers.
        let silent = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}/", silent.local_addr().unwrap());
        let start = std::time::Instant::now();
        let got = crate::async_runtime::block_on(async { client(std::time::Duration::from_millis(300)).get(url).send().await });
        assert!(got.is_err_and(|e| e.is_timeout()));
        assert!(start.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn web_player_address_is_fixed() {
        assert_eq!(WEB_PLAYER_URL, "https://open.spotify.com/");
        let u = reqwest::Url::parse(WEB_PLAYER_URL).unwrap();
        assert_eq!((u.scheme(), u.host_str(), u.path(), u.query(), u.fragment()), ("https", Some("open.spotify.com"), "/", None, None));
    }

    #[test]
    fn api_url_stays_under_me() {
        assert!(api_url("/me/player").is_ok());
        assert!(api_url("/me/player/seek?position_ms=1000").is_ok());
        for bad in ["/me/.\t./.\t./users/x", "/me/../users/x", "/me/%2e%2e/x", "/users/x", "@evil.com/me/x", "/me/x#y", "/me/\\..\\x", "/me/.\n./x"] {
            assert!(api_url(bad).is_err(), "{bad:?} must be refused");
        }
    }
}
