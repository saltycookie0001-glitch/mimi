//! Ask Mimi: one short question to an OpenAI-compatible chat endpoint. By default the owner's 9Router on
//! this PC (http://localhost:20128/v1); other users can set their own address, model and key in Settings.
//! The tile on the main menu shows only while the address answers. Nothing is kept: no history, no log.
//! Network rules: net.rs. The key: cred.rs (Windows Credential Manager only). The 60 s status probe sends no key.
//! A question streams its answer to the page (run.rs, live.rs, sse.rs); the page may send the last few turns with it (memory only: Rust keeps none).

pub(crate) mod cred;
mod live;
mod net;
mod run;
mod sse;

use net::{Endpoint, Probe, parse_base};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const DEFAULT_BASE: &str = "http://localhost:20128/v1";
// ponytail: a fast free model of the owner's 9Router routing table. Other users type their own model name in Settings.
const DEFAULT_MODEL: &str = "cf/@cf/meta/llama-3.1-8b-instruct-fp8-fast";
const PROMPT_MAX: usize = 600;

#[derive(Clone, Serialize, Deserialize)]
struct Config {
    base: String,
    model: String,
    /// The origin (scheme://host:port) the owner agreed to send questions to (empty for this PC).
    #[serde(default)]
    consent_host: String,
}

impl Default for Config {
    fn default() -> Self {
        Config { base: DEFAULT_BASE.into(), model: DEFAULT_MODEL.into(), consent_host: String::new() }
    }
}

/// What the page sees: state is "ready", "needs-key" or "off".
#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Status {
    state: &'static str,
    host: String,
}

static PATH: OnceLock<PathBuf> = OnceLock::new();
static NUDGE: OnceLock<Sender<()>> = OnceLock::new();
static LAST: Mutex<Option<Status>> = Mutex::new(None);
/// Held while the address and key are read or changed, so a question never pairs one address with another one's key.
static GATE: Mutex<()> = Mutex::new(());

/// Counts every change of the address, model or key (changed under GATE). The page sends the number it knows with each question:
/// turns written for an older setup are never sent to a new address or key, even if the page did not hear of the change yet.
static GEN: AtomicU64 = AtomicU64::new(1);
/// Set when GEN moved, until changed() has told the page (a save that fails halfway still moves it).
static GEN_BUMPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn bump_gen() {
    GEN.fetch_add(1, Ordering::SeqCst);
    GEN_BUMPED.store(true, Ordering::SeqCst);
}

/// The saved address, its key and the setup number, read together.
fn snapshot() -> (Config, Option<String>, u64) {
    let _g = GATE.lock().unwrap_or_else(|e| e.into_inner());
    let c = load();
    (c, cred::get(), GEN.load(Ordering::SeqCst))
}

fn gen_check(page: u64, now: u64) -> Result<(), String> {
    if page == now { Ok(()) } else { Err("The setup changed. Ask again.".into()) }
}

/// The setup number, for the page.
#[tauri::command]
pub fn ask_gen() -> u64 {
    GEN.load(Ordering::SeqCst)
}

fn load() -> Config {
    let c: Config = PATH.get().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if model_ok(&c.model) { c } else { Config { model: DEFAULT_MODEL.into(), ..c } }
}

fn model_ok(m: &str) -> bool {
    !m.is_empty() && m.len() <= 100 && m.bytes().all(|b| b.is_ascii_alphanumeric() || b"._:/@+-".contains(&b))
}

fn nudge() {
    if let Some(n) = NUDGE.get() {
        let _ = n.send(());
    }
}

/// The endpoint of a saved config, if it may be used: valid, and for a host that is not this PC, agreed to.
fn endpoint_of(c: &Config) -> Result<Endpoint, String> {
    let ep = parse_base(&c.base)?;
    if !ep.loopback && c.consent_host != ep.origin {
        return Err("Allow sending your questions to this address in Settings.".into());
    }
    Ok(ep)
}

fn check() -> Status {
    let c = { let _g = GATE.lock().unwrap_or_else(|e| e.into_inner()); load() };
    let Ok(ep) = endpoint_of(&c) else { return Status { state: "off", host: String::new() } };
    // The probe never sends the key (it would go out every minute).
    let state = match net::probe(&ep, None) {
        Probe::Ready => "ready",
        Probe::NeedsKey if cred::present() => "ready", // the address answers; the key is checked when a question is asked
        Probe::NeedsKey => "needs-key",
        Probe::Off => "off",
    };
    Status { state, host: ep.host }
}

pub fn spawn(app: &AppHandle) {
    if let Ok(dir) = app.path().app_config_dir() {
        let _ = PATH.set(dir.join("ask.json"));
    }
    let (tx, rx) = mpsc::channel();
    let _ = NUDGE.set(tx);
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = rx.recv_timeout(Duration::from_secs(3)); // after the page has started
        loop {
            let st = check();
            *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(st.clone());
            let _ = app.emit("ask-status", &st);
            // This PC: look every minute. A web service: every 5 minutes (be polite).
            let wait = if parse_base(&load().base).is_ok_and(|e| e.loopback) { 60 } else { 300 };
            if rx.recv_timeout(Duration::from_secs(wait)).is_ok() {
                while rx.try_recv().is_ok() {}
            }
        }
    });
}

#[tauri::command]
pub fn ask_status() -> Status {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or(Status { state: "off", host: String::new() })
}

#[derive(Serialize)]
pub struct Shown {
    base: String,
    model: String,
    key_saved: bool,
    consent: bool,
    default_base: &'static str,
}

/// For the Settings fields. The key itself is never sent: only whether one is saved.
#[tauri::command]
pub fn ask_config() -> Shown {
    let c = { let _g = GATE.lock().unwrap_or_else(|e| e.into_inner()); load() };
    let consent = parse_base(&c.base).is_ok_and(|e| !e.loopback && c.consent_host == e.origin);
    Shown { base: c.base, model: c.model, key_saved: cred::present(), consent, default_base: DEFAULT_BASE }
}

/// Saves address, model and (when given) the key. A new origin (scheme, host or port) drops the old key: it was meant for the old one.
/// consent: the host the owner ticked "send my questions to ..." for (needed for any host that is not this PC; it must be this address's host).
#[tauri::command(async)]
pub fn ask_set(app: AppHandle, base: String, model: String, key: Option<String>, consent: String) -> Result<(), String> {
    let r = set(base, model, key, consent);
    announce(&app); // also after a save that failed halfway: the setup number moved, so the page must hear of it
    r
}

fn announce(app: &AppHandle) {
    if GEN_BUMPED.swap(false, Ordering::SeqCst) {
        changed(app);
    }
}

/// The address, model or key changed: a question in flight ends, and the page forgets its turns (they belong to the old setup).
fn changed(app: &AppHandle) {
    run::cancel_all();
    let _ = app.emit("ask-config", GEN.load(Ordering::SeqCst));
}

fn set(base: String, model: String, key: Option<String>, consent: String) -> Result<(), String> {
    let ep = parse_base(&base)?;
    net::refuse_private(&ep)?;
    let model = model.trim().to_string();
    if !model_ok(&model) {
        return Err("The model name has odd characters.".into());
    }
    if !ep.loopback && !consent.trim().eq_ignore_ascii_case(&ep.host) {
        return Err(format!("Tick the box to allow sending your questions to {}.", ep.host));
    }
    let key = key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
    if let Some(k) = &key
        && !cred::key_ok(k)
    {
        return Err("The key looks wrong: visible letters, digits and symbols only (no spaces), up to 400 characters.".into());
    }
    let _g = GATE.lock().unwrap_or_else(|e| e.into_inner());
    bump_gen(); // before any part is written
    let old = load();
    if parse_base(&old.base).map(|o| o.origin).ok().as_deref() != Some(ep.origin.as_str()) {
        cred::clear()?; // never go on with the old key if it could not be removed
    }
    let saved = key.is_some();
    if let Some(k) = key {
        cred::set(&k)?;
    }
    if let Err(e) = save(&Config { base: ep.base, model, consent_host: if ep.loopback { String::new() } else { ep.origin } }) {
        if saved {
            let _ = cred::clear(); // do not leave a new key under the old address
        }
        return Err(e);
    }
    nudge();
    Ok(())
}

fn save(c: &Config) -> Result<(), String> {
    let path = PATH.get().ok_or("no config folder")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_string(c).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn ask_key_clear(app: AppHandle) -> Result<(), String> {
    let r = {
        let _g = GATE.lock().unwrap_or_else(|e| e.into_inner());
        bump_gen();
        cred::clear().map(|()| nudge())
    }; // the lock ended
    announce(&app);
    r
}

/// Back to the default address; the key and the saved agreement go too.
#[tauri::command]
pub fn ask_reset(app: AppHandle) -> Result<(), String> {
    let r: Result<(), String> = (|| {
        let _g = GATE.lock().unwrap_or_else(|e| e.into_inner());
        bump_gen();
        cred::clear()?;
        if let Some(p) = PATH.get() {
            let _ = std::fs::remove_file(p);
        }
        nudge();
        Ok(())
    })(); // the lock ended with the closure
    announce(&app);
    r
}

/// Clamp a question: control characters become spaces, 1..=600 characters.
fn prompt_of(s: &str) -> Option<String> {
    let t: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let t = t.trim();
    (!t.is_empty() && t.chars().count() <= PROMPT_MAX).then(|| t.to_string())
}

/// Starts a question. The answer comes as "ask-chunk" and "ask-end" events with this id (run.rs). history: the earlier turns (checked again here).
/// An error here means nothing was started.
#[tauri::command(async)]
pub fn ask_start(app: AppHandle, id: String, prompt: String, history: Vec<run::Turn>, setup: u64) -> Result<(), String> {
    let q = prompt_of(&prompt).ok_or("Ask a short question (up to 600 letters).")?;
    let mut msgs = run::history_of(history)?;
    msgs.push(live::Msg { role: "user", text: q });
    let slot = run::SLOTS.take().ok_or("Wait for the last answer first.")?;
    let cancel = Arc::new(live::Cancel::default());
    let reg = run::Reg::new(&id, cancel.clone()).ok_or("Ask Mimi could not start this question.")?;
    let (cfg, key, now_gen) = snapshot(); // the address, its key and the setup number, read together; no lock is held after this line
    gen_check(setup, now_gen)?; // the page's turns belong to another setup: nothing is sent
    let ep = endpoint_of(&cfg)?;
    run::spawn(app, id, ep, cfg.model, key, msgs, cancel, slot, reg);
    Ok(())
}

/// Stop: ends the question with this id at once (also a silent server). Unknown ids do nothing.
#[tauri::command]
pub fn ask_cancel(id: String) {
    run::cancel(&id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_of_an_older_setup_are_refused() {
        assert!(gen_check(5, 5).is_ok());
        assert!(gen_check(4, 5).is_err());
        assert!(gen_check(0, 5).is_err());
        let before = ask_gen();
        GEN.fetch_add(1, Ordering::SeqCst); // what set(), ask_key_clear() and ask_reset() do under GATE
        assert!(gen_check(before, ask_gen()).is_err(), "a page that did not hear of the change is refused");
        assert!(gen_check(ask_gen(), ask_gen()).is_ok());
    }

    #[test]
    fn prompt_limits() {
        assert_eq!(prompt_of("  hi\nthere\u{7} ").as_deref(), Some("hi there"));
        assert_eq!(prompt_of(""), None);
        assert_eq!(prompt_of(" \n "), None);
        assert!(prompt_of(&"a".repeat(600)).is_some());
        assert_eq!(prompt_of(&"a".repeat(601)), None);
        assert!(prompt_of(&"é".repeat(600)).is_some(), "characters, not bytes");
    }

    #[test]
    fn a_host_that_is_not_this_pc_needs_the_owner_to_agree() {
        let mut c = Config { base: "https://api.example.com/v1".into(), ..Config::default() };
        assert!(endpoint_of(&c).is_err(), "no agreement yet");
        c.consent_host = "https://other.example.com".into();
        assert!(endpoint_of(&c).is_err(), "agreed to another host");
        c.consent_host = "https://api.example.com:8443".into();
        assert!(endpoint_of(&c).is_err(), "agreed to another port");
        c.consent_host = "http://api.example.com".into();
        assert!(endpoint_of(&c).is_err(), "agreed to another scheme");
        c.consent_host = "https://api.example.com".into();
        assert!(endpoint_of(&c).is_ok());
        assert!(endpoint_of(&Config::default()).is_ok(), "this PC needs no agreement");
        assert!(endpoint_of(&Config { base: "http://example.com/v1".into(), consent_host: "http://example.com".into(), ..Config::default() }).is_err(), "plain http is never allowed for a web host");
    }

    #[test]
    fn model_names() {
        for ok in [DEFAULT_MODEL, "gpt-4o-mini", "meta-llama/Llama-3.1-8B:free", "auto"] {
            assert!(model_ok(ok), "{ok}");
        }
        for bad in ["", "a b", "a\nb", "x\"y", &"m".repeat(101)] {
            assert!(!model_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_config_file_holds_no_key() {
        let json = serde_json::to_string(&Config::default()).unwrap();
        assert!(!json.to_ascii_lowercase().contains("key"), "{json}");
    }
}
