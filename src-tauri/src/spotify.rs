//! Spotify Web API link. The owner signs in once in the browser (PKCE, no client secret),
//! Mimi keeps the refresh token, and the UI calls `/me/...` endpoints through `spotify_api`.

pub(crate) mod login;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::datafile::{self, Fail};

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

/// A renewed refresh token that spotify.json does not hold yet, because another program held the file. Never logged.
#[derive(Clone)]
struct Renewed {
    /// The token the file still holds.
    old: String,
    new: String,
}

static RENEWED: Mutex<Option<Renewed>> = Mutex::new(None);
/// One write of spotify.json at a time (a held file fails at once, so no one waits long).
static FILE: Mutex<()> = Mutex::new(());

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Err: the file is there but cannot be read, so it must not be saved over. No file or a damaged one reads as empty.
fn load(app: &AppHandle) -> Result<Config, String> {
    config_path(app).map_or_else(|| Ok(Config::default()), |p| load_renewed(&p, &RENEWED))
}

/// load_file, with a waiting token in place of the old one. Nothing is written here.
fn load_renewed(p: &Path, renewed: &Mutex<Option<Renewed>>) -> Result<Config, String> {
    let waiting = locked(renewed).clone(); // before the read: flush_file writes first and forgets after
    let mut cfg = load_file(p)?;
    if let Some(r) = waiting.filter(|r| r.old == cfg.refresh_token) {
        cfg.refresh_token = r.new;
    }
    Ok(cfg)
}

/// Writes the waiting token. It is forgotten once the file has it, or when the file holds something else
/// (a logout, a new sign in). false: it still waits.
fn flush_file(p: &Path, renewed: &Mutex<Option<Renewed>>) -> bool {
    let _one = locked(&FILE);
    let Some(r) = locked(renewed).clone() else { return true };
    match datafile::read::<Config>(p) {
        Ok(Some(mut cfg)) if cfg.refresh_token == r.old => {
            cfg.refresh_token.clone_from(&r.new);
            if save_file(p, &cfg).is_err() {
                return false;
            }
        }
        Err(Fail::Held(_)) => return false,
        _ => {}
    }
    let mut slot = locked(renewed);
    if slot.as_ref().is_some_and(|x| x.new == r.new) {
        *slot = None;
    }
    slot.is_none()
}

/// Spotify gave a new token for `used`; the old one is dead. It is kept in memory first, then written.
/// Ok(true): the file is held, so it still waits. Err: the owner logged out while the request ran.
fn renew(p: &Path, renewed: &Mutex<Option<Renewed>>, used: &str, new: String) -> Result<bool, String> {
    {
        let mut slot = locked(renewed);
        // Renewed twice while held: the file still holds the first old token.
        let old = match slot.take() {
            Some(r) if r.new == used => r.old,
            _ => used.to_string(),
        };
        *slot = Some(Renewed { old, new });
    }
    let waiting = !flush_file(p, renewed);
    // Do not undo a logout that happened while the request was running.
    if load_renewed(p, renewed).is_ok_and(|c| c.refresh_token.is_empty()) {
        return Err("Spotify is not connected.".into());
    }
    Ok(waiting)
}

/// One thread, started at the first wait: it tries every 2 s while a token waits.
fn retry_later(p: PathBuf) {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(2));
                // Probed without the write lock; a held file is left for the next round.
                let waits = locked(&RENEWED).is_some();
                if waits && !matches!(datafile::read::<Config>(&p), Err(Fail::Held(_))) {
                    flush_file(&p, &RENEWED);
                }
            }
        });
    });
}

/// A file held at start reads as "not connected" in the tray and the page: this tells them when it is free.
pub fn watch_held(app: &AppHandle) {
    /// One watcher at a time.
    static WATCHING: AtomicBool = AtomicBool::new(false);
    let Some(p) = config_path(app) else { return };
    let held = move || matches!(datafile::read::<Config>(&p), Err(Fail::Held(_)));
    if !held() || WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        while held() {
            std::thread::sleep(Duration::from_secs(2));
        }
        WATCHING.store(false, Ordering::SeqCst);
        let _ = app.emit("spotify-status", spotify_status(app.clone()));
    });
}

/// At exit: two tries.
pub fn flush(app: &AppHandle) {
    let Some(p) = config_path(app) else { return };
    if !flush_file(&p, &RENEWED) {
        std::thread::sleep(Duration::from_millis(200));
        flush_file(&p, &RENEWED);
    }
}

fn load_file(p: &Path) -> Result<Config, String> {
    // One try, no wait: status and tray calls run on the main thread.
    match datafile::read::<Config>(p) {
        Ok(c) => Ok(c.unwrap_or_default()),
        Err(Fail::Held(_)) => Err("The Spotify settings file could not be read. Try again.".into()),
        Err(Fail::Damaged(_)) => Ok(Config::default()),
    }
}

fn save(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let _one = locked(&FILE);
    save_file(&config_path(app).ok_or("no config folder")?, cfg)
}

fn save_file(p: &Path, cfg: &Config) -> Result<(), String> {
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    match datafile::read::<Config>(p) {
        Err(Fail::Held(_)) => return Err("The Spotify settings file could not be read. Try again.".into()),
        Err(Fail::Damaged(_)) if !datafile::keep(p) => return Err("The damaged Spotify settings file could not be set aside.".into()),
        _ => {}
    }
    // Temp file, then rename: a read during the write never sees half a file.
    let tmp = p.with_extension("tmp");
    let done = datafile::write_synced(&tmp, json.as_bytes()).and_then(|_| std::fs::rename(&tmp, p));
    done.map_err(|e| {
        let _ = std::fs::remove_file(&tmp); // it holds the token
        e.to_string()
    })
}

fn status_of(cfg: &Config) -> Status {
    Status { configured: !cfg.client_id.trim().is_empty(), connected: !cfg.refresh_token.is_empty() }
}

pub fn is_connected(app: &AppHandle) -> bool {
    load(app).is_ok_and(|c| !c.refresh_token.is_empty())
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
    let cfg = load(&app);
    if cfg.is_err() {
        watch_held(&app); // held only now, not at start: the page hears when it is free
    }
    status_of(&cfg.unwrap_or_default())
}

/// Saves the Client ID from the setup panel (spotify-setup.ts). Not a secret: PKCE needs no client secret.
#[tauri::command]
pub fn spotify_set_client(app: AppHandle, id: String) -> Result<(), String> {
    let id = id.trim();
    if id.len() != 32 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("A Client ID has 32 letters and numbers. Copy it again from the Spotify app page.".into());
    }
    let mut cfg = load(&app)?;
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
    if let Ok(cfg) = load(&app) {
        let _ = app.emit("spotify-status", status_of(&cfg));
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
    let mut cfg = load(app)?;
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
        let p = config_path(app).ok_or("no config folder")?;
        if renew(&p, &RENEWED, &cfg.refresh_token, rt)? {
            retry_later(p);
        }
    }
    *sp.access.lock().unwrap() = Some((tok.access_token.clone(), Instant::now() + Duration::from_secs(tok.expires_in)));
    Ok(tok.access_token)
}

#[tauri::command]
pub fn spotify_logout(app: AppHandle, sp: State<'_, Spotify>) -> Result<(), String> {
    logout(&app, &sp)
}

pub fn logout(app: &AppHandle, sp: &Spotify) -> Result<(), String> {
    let mut cfg = load(app)?;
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
    use super::{Config, Renewed, WEB_PLAYER_URL, api_url, flush_file, load_file, load_renewed, renew, save_file};
    use std::sync::Mutex;

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mimi-spotify-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("spotify.json")
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_file_keeps_the_token() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = temp("locked");
        let good = r#"{"client_id":"0123456789abcdef0123456789abcdef","refresh_token":"keep-this"}"#;
        std::fs::write(&p, good).unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(2).open(&p).unwrap(); // others may write, but not read
        // What logout does: read, clear the token, save.
        let done = load_file(&p).and_then(|mut c| {
            c.refresh_token.clear();
            save_file(&p, &c)
        });
        assert!(done.is_err());
        drop(lock);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), good);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    const SIGNED_IN: &str = r#"{"client_id":"0123456789abcdef0123456789abcdef","refresh_token":"first"}"#;

    #[cfg(windows)]
    #[test]
    fn a_renewed_token_waits_while_the_file_is_held() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = temp("renewed");
        std::fs::write(&p, SIGNED_IN).unwrap();
        let waiting = Mutex::new(None);
        let lock = std::fs::OpenOptions::new().read(true).share_mode(2).open(&p).unwrap(); // others may write, but not read
        assert_eq!(renew(&p, &waiting, "first", "second".into()), Ok(true));
        assert_eq!(renew(&p, &waiting, "second", "third".into()), Ok(true));
        assert!(!flush_file(&p, &waiting));
        drop(lock);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), SIGNED_IN, "nothing was written over the held file");
        assert_eq!(load_renewed(&p, &waiting).map(|c| c.refresh_token), Ok("third".into()));
        assert!(flush_file(&p, &waiting));
        assert_eq!(load_file(&p).map(|c| c.refresh_token), Ok("third".into()));
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn a_waiting_token_never_undoes_a_logout() {
        let p = temp("logout");
        let out = r#"{"client_id":"0123456789abcdef0123456789abcdef","refresh_token":""}"#;
        std::fs::write(&p, out).unwrap();
        let waiting = Mutex::new(Some(Renewed { old: "first".into(), new: "second".into() }));
        assert!(flush_file(&p, &waiting));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), out);
        assert!(waiting.lock().unwrap().is_none());
        assert!(renew(&p, &waiting, "first", "second".into()).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), out);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_cannot_be_read_is_not_saved_over() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = temp("unreadable");
        std::fs::write(&p, SIGNED_IN).unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(2).open(&p).unwrap();
        assert!(save_file(&p, &Config::default()).is_err());
        drop(lock);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), SIGNED_IN);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn a_damaged_file_is_kept_as_bak() {
        let p = temp("damaged");
        std::fs::write(&p, "{broken").unwrap();
        save_file(&p, &Config::default()).unwrap();
        assert_eq!(std::fs::read_to_string(p.with_extension("json.bak")).unwrap(), "{broken");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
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
