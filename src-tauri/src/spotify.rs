//! Spotify Web API link. The owner signs in once in the browser (PKCE, no client secret),
//! Mimi keeps the refresh token, and the UI calls `/me/...` endpoints through `spotify_api`.

pub(crate) mod login;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

// ponytail: the refresh token sits in a plain JSON file in %APPDATA%\com.mimi.island.
// Upgrade path: move it to Windows Credential Manager when Mimi gets a settings screen.
#[derive(Default, Serialize, Deserialize)]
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
    refresh_lock: tauri::async_runtime::Mutex<()>,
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

fn config_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("spotify.json"))
}

fn load(app: &AppHandle) -> Config {
    config_path(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let p = config_path(app).ok_or("no config folder")?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(p, json).map_err(|e| e.to_string())
}

fn status_of(cfg: &Config) -> Status {
    Status { configured: !cfg.client_id.trim().is_empty(), connected: !cfg.refresh_token.is_empty() }
}

pub fn is_connected(app: &AppHandle) -> bool {
    !load(app).refresh_token.is_empty()
}

pub fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[tauri::command]
pub fn spotify_status(app: AppHandle) -> Status {
    status_of(&load(&app))
}

/// Saves the Client ID from the setup panel (spotify-setup.ts). Not a secret: PKCE needs no client secret.
#[tauri::command]
pub fn spotify_set_client(app: AppHandle, id: String) -> Result<(), String> {
    let id = id.trim();
    if id.len() != 32 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("A Client ID has 32 letters and numbers. Copy it again from the Spotify app page.".into());
    }
    let mut cfg = load(&app);
    if cfg.client_id != id {
        cfg.client_id = id.to_string();
        cfg.refresh_token.clear(); // a new app needs a new login
    }
    save(&app, &cfg)?;
    let _ = app.emit("spotify-status", status_of(&cfg));
    Ok(())
}

/// Opens the Spotify developer dashboard (a fixed address) in the browser.
#[tauri::command]
pub fn spotify_dashboard(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url("https://developer.spotify.com/dashboard", None::<&str>).map_err(|e| e.to_string())
}

/// The Spotify web player. A fixed address: the page cannot pass its own (the command has no argument).
pub const WEB_PLAYER_URL: &str = "https://open.spotify.com/";

/// "Open in browser": opens the web player in the default browser. Mimi's normal player then controls it through the Windows media session.
#[tauri::command]
pub fn spotify_web_open(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url(WEB_PLAYER_URL, None::<&str>).map_err(|_| "Could not open the browser.".to_string())
}

#[tauri::command]
pub async fn spotify_login(app: AppHandle) -> Result<(), String> {
    connect(app).await
}

/// Opens the Spotify login in the browser and waits for the owner to allow Mimi.
pub async fn connect(app: AppHandle) -> Result<(), String> {
    let sp = app.state::<Spotify>();
    {
        let mut busy = sp.login_busy.lock().unwrap();
        if *busy {
            return Err("Login is already open in your browser.".into());
        }
        *busy = true;
    }
    let res = login::login(&app, &sp).await;
    *sp.login_busy.lock().unwrap() = false;
    let _ = app.emit("spotify-status", status_of(&load(&app)));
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

/// A valid access token; refreshes it when it is about to expire.
async fn token(app: &AppHandle, sp: &Spotify) -> Result<String, String> {
    let cached = || {
        sp.access.lock().unwrap().clone().filter(|(_, exp)| Instant::now() + Duration::from_secs(60) < *exp).map(|(t, _)| t)
    };
    if let Some(t) = cached() {
        return Ok(t);
    }
    let _guard = sp.refresh_lock.lock().await;
    // Another call may have refreshed while this one waited for the lock.
    if let Some(t) = cached() {
        return Ok(t);
    }
    let mut cfg = load(app);
    if cfg.refresh_token.is_empty() {
        return Err("Spotify is not connected.".into());
    }
    let form = [("grant_type", "refresh_token"), ("refresh_token", cfg.refresh_token.as_str()), ("client_id", cfg.client_id.trim())];
    let tok = match request_token(sp, &form).await {
        Ok(t) => t,
        Err(e) if e.starts_with("token 400") && e.contains("invalid_grant") => {
            // The owner removed access or the token expired: ask for a new login.
            cfg.refresh_token.clear();
            let _ = save(app, &cfg);
            let _ = app.emit("spotify-status", status_of(&cfg));
            return Err("Spotify login expired. Connect again.".into());
        }
        Err(e) => return Err(e),
    };
    if let Some(rt) = tok.refresh_token {
        // Do not undo a logout that happened while the request was running.
        let mut now = load(app);
        if now.refresh_token.is_empty() {
            return Err("Spotify is not connected.".into());
        }
        now.refresh_token = rt;
        save(app, &now)?;
    }
    *sp.access.lock().unwrap() = Some((tok.access_token.clone(), Instant::now() + Duration::from_secs(tok.expires_in)));
    Ok(tok.access_token)
}

#[tauri::command]
pub fn spotify_logout(app: AppHandle, sp: State<'_, Spotify>) -> Result<(), String> {
    logout(&app, &sp)
}

pub fn logout(app: &AppHandle, sp: &Spotify) -> Result<(), String> {
    let mut cfg = load(app);
    cfg.refresh_token.clear();
    save(app, &cfg)?;
    *sp.access.lock().unwrap() = None;
    let _ = app.emit("spotify-status", status_of(&cfg));
    Ok(())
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
#[tauri::command]
pub async fn spotify_api(app: AppHandle, sp: State<'_, Spotify>, method: String, path: String, body: Option<Value>) -> Result<Value, String> {
    let url = api_url(&path)?;
    let m = match method.as_str() {
        "GET" => reqwest::Method::GET,
        "PUT" => reqwest::Method::PUT,
        "POST" => reqwest::Method::POST,
        "DELETE" => reqwest::Method::DELETE,
        _ => return Err("bad method".into()),
    };
    for attempt in 0..2 {
        let tok = token(&app, &sp).await?;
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
            let msg = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v["error"]["message"].as_str().map(String::from))
                .unwrap_or_else(|| format!("Spotify error {}", st.as_u16()));
            return Err(msg);
        }
        return Ok(serde_json::from_str(&text).unwrap_or(Value::Null));
    }
    Err("Spotify login failed.".into())
}

#[cfg(test)]
mod tests {
    use super::{api_url, WEB_PLAYER_URL};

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
