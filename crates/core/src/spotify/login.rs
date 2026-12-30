//! Spotify login in the browser (PKCE): opens the consent page and waits on a loopback port.

use super::{Spotify, emit, enc, load, request_token, save};
use crate::host::{Open, Opener};
use crate::media::base64;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, Instant};

/// Register exactly this redirect URI in the Spotify developer dashboard.
const PORT: u16 = 43821;
const REDIRECT: &str = "http://127.0.0.1:43821/callback";
const SCOPES: &str = "user-read-playback-state user-modify-playback-state user-read-currently-playing \
    user-library-read user-library-modify playlist-read-private playlist-read-collaborative";

pub(crate) fn b64url(data: &[u8]) -> String {
    base64(data).replace('+', "-").replace('/', "_").trim_end_matches('=').to_string()
}

pub(crate) fn random(n: usize) -> Result<String, String> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).map_err(|e| e.to_string())?;
    Ok(b64url(&buf))
}

pub(super) async fn login(open: &Opener, sp: &Spotify) -> Result<(), String> {
    let mut cfg = load()?;
    let client_id = cfg.client_id.trim().to_string();
    if client_id.is_empty() {
        // No Spotify app yet: Mimi shows its setup panel (spotify-setup.ts), also for the tray item.
        emit("spotify-setup", &());
        return Err("Set up Spotify in Mimi first.".into());
    }
    let verifier = random(48)?;
    let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
    let state = random(16)?;
    let listener = TcpListener::bind(("127.0.0.1", PORT)).map_err(|e| format!("Port {PORT} is busy: {e}"))?;
    let url = format!(
        "https://accounts.spotify.com/authorize?response_type=code&client_id={}&scope={}&redirect_uri={}\
         &code_challenge_method=S256&code_challenge={challenge}&state={state}",
        enc(&client_id),
        enc(SCOPES),
        enc(REDIRECT)
    );
    open(Open::Url(url))?;
    let code = crate::async_runtime::spawn_blocking(move || wait_for_code(listener, &state)).await.map_err(|e| e.to_string())??;

    let form = [("grant_type", "authorization_code"), ("code", code.as_str()), ("redirect_uri", REDIRECT), ("client_id", client_id.as_str()), ("code_verifier", verifier.as_str())];
    let tok = request_token(sp, &form).await?;
    cfg.refresh_token = tok.refresh_token.clone().ok_or("Spotify sent no refresh token")?;
    // A held file must not undo the login: the token waits in memory and is written later.
    let _ = save(&cfg);
    *sp.access.lock().unwrap() = Some((tok.access_token, Instant::now() + Duration::from_secs(tok.expires_in)));
    Ok(())
}

/// Waits (at most 3 minutes) for the browser to come back to the loopback redirect.
fn wait_for_code(listener: TcpListener, state: &str) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(180);
    while Instant::now() < deadline {
        let Ok((mut conn, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(150));
            continue;
        };
        let _ = conn.set_nonblocking(false);
        let _ = conn.set_read_timeout(Some(Duration::from_secs(5)));
        let mut buf = [0u8; 4096];
        let n = conn.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]);
        let target = req.lines().next().and_then(|l| l.split(' ').nth(1)).unwrap_or("");
        let Some(query) = target.strip_prefix("/callback?") else {
            let _ = conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        };
        let param = |k: &str| query.split('&').find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('=')));
        let result = match (param("code"), param("state"), param("error")) {
            (_, Some(s), Some(err)) if s == state => Err(format!("Spotify login was not allowed ({err}).")),
            (Some(code), Some(s), None) if s == state => Ok(code.to_string()),
            _ => {
                // Not our login reply (stray retry or another program): ignore it and keep waiting.
                let _ = conn.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                continue;
            }
        };
        let msg = if result.is_ok() {
            crate::lang::tr(
                "Mimi is connected to Spotify. You can close this tab.",
                "Mimi подключён к Spotify. Эту вкладку можно закрыть.",
                "Mimi və Spotify arasında əlaqə quruldu. Bu səhifəni bağlaya bilərsiniz.",
            )
        } else {
            crate::lang::tr(
                "Mimi could not connect to Spotify. Close this tab and try again.",
                "Mimi не удалось подключиться к Spotify. Закрой вкладку и попробуй ещё раз.",
                "Mimi Spotify ilə əlaqə qura bilmədi. Səhifəni bağlayın və yenidən cəhd edin.",
            )
        };
        let body = format!(
            "<!doctype html><meta charset=utf-8><title>Mimi</title><body style=\"font-family:sans-serif;background:#141118;color:#F4F1F8;display:grid;place-items:center;height:90vh\"><h2>{msg}</h2>"
        );
        let _ = write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        return result;
    }
    Err("Spotify login timed out.".into())
}
