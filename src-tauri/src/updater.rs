//! In-app updates from GitHub Releases (tauri-plugin-updater). Every update is signed: Mimi holds
//! the public key (tauri.conf.json, plugins.updater.pubkey) and refuses a file it did not sign.

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::{Error, Update, UpdaterExt};

/// The release page of one version (never "releases/latest": it can point to an old version).
const RELEASE_PAGE: &str = "https://github.com/saltycookie0001-glitch/mimi/releases/tag/v";
/// Where "Download" goes when no valid version is known (a fixed address, never from the page).
const RELEASES_PAGE: &str = "https://github.com/saltycookie0001-glitch/mimi/releases";
/// A line that does not connect in 15 s, or sends nothing for 30 s, ends as a network error. There is no total timeout: a slow line may take as long as it needs.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(30);

#[path = "update_sched.rs"]
mod sched;

/// Strict x.y.z: three groups of digits (no leading zero), nothing else. The version comes from the updater, but the URL is built only from a checked string.
pub fn valid_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()) && (*p == "0" || !p.starts_with('0')))
}

/// The download page for a version, or None when the version is not strict x.y.z.
pub fn release_url(version: &str) -> Option<String> {
    valid_version(version).then(|| format!("{RELEASE_PAGE}{version}"))
}

/// The page "Download" opens: the tag page of a valid version, else the fixed releases page.
pub fn download_url(version: &str) -> String {
    release_url(version).unwrap_or_else(|| RELEASES_PAGE.to_string())
}

/// Connect and read timeouts only (see CONNECT_TIMEOUT).
pub fn tune(b: reqwest::ClientBuilder, connect: Duration, read: Duration) -> reqwest::ClientBuilder {
    b.connect_timeout(connect).read_timeout(read)
}

/// The next whole percent to tell the page, or None: the number never goes back and never repeats within one attempt.
pub fn next_pct(last: i64, got: u64, total: Option<u64>) -> Option<i64> {
    let t = total.filter(|t| *t > 0)?;
    let pct = (got.saturating_mul(100) / t).min(100) as i64;
    (pct > last).then_some(pct)
}

/// What went wrong, in five kinds the page has plain texts for. The raw text stays in "detail" (Settings shows it).
pub fn classify(e: &Error) -> &'static str {
    match e {
        // Error::Network is only made by the plugin for a download answered with an HTTP status (404, 403, 5xx): the file is not there now.
        // A line that fails or stalls is Error::Reqwest (see the stall test).
        Error::Network(_) | Error::ReleaseNotFound => "unavailable",
        Error::Reqwest(_) => "network",
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) | Error::SignedVersionMismatch { .. } | Error::MissingSignedVersion => "signature",
        Error::Io(_) | Error::TempDirNotOnSameMountPoint | Error::PreviousAppNotRestored(_) | Error::BinaryNotFoundInArchive | Error::FailedToDetermineExtractPath | Error::InvalidUpdaterFormat | Error::TempDirNotFound => "installer",
        #[cfg(windows)]
        Error::Extract(_) => "installer",
        _ => "other",
    }
}

/// The error the page gets from update_install: a kind and the raw text.
#[derive(Serialize, Clone)]
pub struct UpdateErr {
    kind: &'static str,
    detail: String,
}
impl UpdateErr {
    fn other(detail: &str) -> Self {
        Self { kind: "other", detail: detail.into() }
    }
    fn from(e: &Error) -> Self {
        Self { kind: classify(e), detail: e.to_string() }
    }
}

/// What the page asks for after a reload: the download that runs, or how the last one ended.
#[derive(Serialize, Clone)]
pub struct Status {
    state: &'static str, // idle, down, inst, fail
    pct: i64,            // 0..100, or -1 when the size is unknown
    version: String,
    kind: &'static str,
    detail: String,
}
static STATUS: Mutex<Status> = Mutex::new(Status { state: "idle", pct: 0, version: String::new(), kind: "other", detail: String::new() });
// LOCK RULES (checked by a test that reads this file): PENDING and STATUS are only locked through the helpers below. A guard lives for one
// statement and is dropped at its end: never two guards at once (so there is no lock order to break), never across an await, an emit, or a call
// that locks. Read values into a let first, then use them. A poisoned lock is used as it is (the data is plain).
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn pending_version() -> Option<String> {
    lock(&PENDING).as_ref().map(|u| u.version.clone())
}
fn pending_update() -> Option<Update> {
    lock(&PENDING).clone()
}
fn set_pending(u: Option<Update>) {
    *lock(&PENDING) = u;
}
fn announced() -> Option<String> {
    lock(&ANNOUNCED).clone()
}
fn set_announced(v: Option<String>) {
    *lock(&ANNOUNCED) = v;
}
fn status_now() -> Status {
    lock(&STATUS).clone()
}
fn set_status_to(s: Status) {
    *lock(&STATUS) = s;
}

/// A new attempt starts: "down", 0 %, no old failure (a reload during the extra check then shows "Starting", never an old failure).
fn begin_status(version: &str) {
    set_status_to(Status { state: "down", pct: 0, version: version.into(), kind: "other", detail: String::new() });
}
/// The version a new attempt shows: the waiting update's, else the one of the last attempt (a retry after a failed extra check keeps it).
fn attempt_version(pending: Option<&str>, last: &str) -> String {
    pending.unwrap_or(last).to_string()
}
/// The attempt ended without a download (up to date): nothing runs, nothing failed.
fn idle_status() {
    set_status_to(Status { state: "idle", pct: 0, version: String::new(), kind: "other", detail: String::new() });
}
fn set_status(state: &'static str, pct: i64) {
    let mut s = lock(&STATUS);
    s.state = state;
    s.pct = pct;
}

/// Holds the "one install at a time" flag; dropping it (also when the task panics) lets the next try start.
pub struct Busy(&'static AtomicBool);
impl Busy {
    pub fn take(flag: &'static AtomicBool) -> Option<Busy> {
        flag.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).ok().map(|_| Busy(flag))
    }
}
impl Drop for Busy {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

static PENDING: Mutex<Option<Update>> = Mutex::new(None);
/// The version the page was last told about (a background check tells it once per version).
static ANNOUNCED: Mutex<Option<String>> = Mutex::new(None);
/// One install at a time (the main-menu chip and the Settings button can both start one).
static INSTALLING: AtomicBool = AtomicBool::new(false);

fn updater(app: &AppHandle) -> Result<tauri_plugin_updater::Updater, Error> {
    app.updater_builder().configure_client(|b| tune(b, CONNECT_TIMEOUT, READ_TIMEOUT)).build()
}

/// Checks now. A found update is announced ("update-ready") and kept for update_install; when nothing is found the page is told
/// ("update-none") so it drops the dot and the Install key.
async fn check_inner(app: &AppHandle, background: bool) -> Result<Option<String>, Error> {
    if crate::trial::ON {
        return Ok(None); // an update would install over the owner's real Mimi; with nothing found, nothing installs
    }
    let found = updater(app)?.check().await?;
    let version = found.as_ref().map(|u| u.version.clone());
    set_pending(found);
    let was = announced();
    let _ = match (sched::announce(background, was.as_deref(), version.as_deref()), &version) {
        (sched::Announce::Ready, Some(v)) => app.emit("update-ready", v),
        (sched::Announce::None, _) => app.emit("update-none", ()),
        _ => Ok(()),
    };
    set_announced(version.clone());
    Ok(version)
}

/// Checks now. Returns the new version, or None when Mimi is up to date.
pub async fn check(app: &AppHandle) -> Result<Option<String>, String> {
    check_inner(app, false).await.map_err(|e| e.to_string())
}

/// Looks for an update a minute after start, then every 30 minutes, soon after the PC wakes up, and later after errors (update_sched.rs). It only looks and tells the page:
/// nothing installs by itself. It never runs while a download or an install runs. The check is the updater plugin's one small request for latest.json
/// (the plugin gives no ETag, so a conditional request is not possible; the file is about 1 KB). Release builds only: a dev build has no installer to replace.
pub fn spawn(app: &AppHandle) {
    if cfg!(debug_assertions) || crate::trial::ON {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let wall = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut s = sched::Sched::new(wall());
        loop {
            std::thread::sleep(Duration::from_secs(sched::TICK));
            let now = wall();
            if !s.tick(now) {
                continue;
            }
            if INSTALLING.load(Ordering::SeqCst) {
                s.skip(now);
                continue;
            }
            // Offline or GitHub down: quiet, and the next try comes later (nobody is waiting for this check).
            // The check runs as its own task: a panic or a hang (120 s) ends only this check, never the loop. Only the check is cut: an install runs in update_install, not here.
            let (tx, rx) = std::sync::mpsc::channel();
            let a = app.clone();
            let task = tauri::async_runtime::spawn(async move {
                let ok = check_inner(&a, true).await.is_ok();
                let _ = tx.send(ok);
            });
            let ok = sched::wait_check(&rx, sched::CHECK_TIMEOUT);
            if !ok {
                task.abort(); // after an error this does nothing; after a hang it ends the task
            }
            s.done(ok, wall());
        }
    });
}

/// "Check for updates" in the Settings panel: the new version, or None when up to date.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<String>, String> {
    check(&app).await
}

/// The waiting update's version, for a page that loaded after the check.
#[tauri::command]
pub fn update_pending() -> Option<String> {
    pending_version()
}

/// The download that runs (or how the last one ended), for a page that was reloaded in the middle of it.
#[tauri::command]
pub fn update_status() -> Status {
    status_now()
}

fn fail(app: &AppHandle, err: &UpdateErr) {
    {
        let mut s = lock(&STATUS);
        s.state = "fail";
        s.kind = err.kind;
        s.detail = err.detail.clone();
    }
    let _ = app.emit("update-failed", err); // the page that started the download may be gone (reload): a new page reads this too
}

/// Downloads the update, checks its signature, runs the installer and restarts Mimi.
/// Emits "update-progress" (0..100, or -1 once when the size is unknown) while it downloads and "update-installing" when the
/// download is finished (the signature check and the installer come after that point). A failure returns a kind and the raw text
/// (and says "update-failed"). Nothing waiting: a new check runs first. Kind "busy": a download already runs. Kind "none": up to date.
/// The work runs in its own task: a panic becomes kind "other" and frees the flag.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), UpdateErr> {
    let Some(busy) = Busy::take(&INSTALLING) else {
        return Err(UpdateErr { kind: "busy", detail: "The update is already installing.".into() });
    };
    begin_attempt();
    let a = app.clone();
    match tauri::async_runtime::spawn(async move {
        let _busy = busy;
        run(&a).await
    })
    .await
    {
        Ok(r) => r,
        Err(e) => {
            let err = UpdateErr::other(&format!("The update task stopped: {e}"));
            fail(&app, &err);
            Err(err)
        }
    }
}

/// What a new attempt shows and whether the waiting update is dropped first: after a "signature" or "unavailable" failure the cached update
/// (and its signature or file address from an old latest.json) may be stale, so the attempt checks again before it downloads.
fn plan_attempt(pending: Option<&str>, last: &Status) -> (String, bool) {
    (attempt_version(pending, &last.version), last.state == "fail" && matches!(last.kind, "signature" | "unavailable"))
}

/// The start of update_install: reads the values one lock at a time, then sets the status of the new attempt.
fn begin_attempt() {
    let pending = pending_version();
    let last = status_now();
    let (version, fresh) = plan_attempt(pending.as_deref(), &last);
    if fresh {
        set_pending(None);
    }
    begin_status(&version);
}

async fn run(app: &AppHandle) -> Result<(), UpdateErr> {
    let pending = pending_update();
    let up = match pending {
        Some(u) => u,
        None => match check_inner(app, false).await {
            Ok(Some(_)) => match pending_update() {
                Some(u) => u,
                None => {
                    let err = UpdateErr::other("No update is waiting.");
                    fail(app, &err);
                    return Err(err);
                }
            },
            Ok(None) => {
                idle_status(); // check_inner has said "update-none": the page drops the gear and the card
                let _ = app.emit("update-ended", "none"); // and this attempt is over: a page that was reloaded in the middle of it drops "Starting..." too
                return Err(UpdateErr { kind: "none", detail: "Mimi is up to date.".into() });
            }
            Err(e) => {
                let err = UpdateErr::from(&e);
                fail(app, &err);
                return Err(err);
            }
        },
    };
    begin_status(&up.version);
    let (mut got, mut last, mut unknown) = (0u64, -1i64, false);
    let progress = |n: usize, total: Option<u64>| {
        got += n as u64;
        if total.filter(|t| *t > 0).is_none() {
            if !unknown {
                unknown = true;
                set_status("down", -1);
                let _ = app.emit("update-progress", -1);
            }
        } else if let Some(pct) = next_pct(last, got, total) {
            last = pct;
            set_status("down", pct);
            let _ = app.emit("update-progress", pct);
        }
    };
    let finished = || {
        crate::flush_waiting(app); // the installer ends the process without the Exit event
        set_status("inst", 100);
        let _ = app.emit("update-installing", ());
    };
    if let Err(e) = up.download_and_install(progress, finished).await {
        let err = UpdateErr::from(&e);
        fail(app, &err);
        return Err(err);
    }
    // Windows: download_and_install runs the installer (/P /UPDATE /R) and calls process::exit(0) itself
    // (tauri-plugin-updater updater.rs install_inner), so the NSIS installer starts the new Mimi (.onInstSuccess,
    // /R). This restart only runs on other platforms.
    app.restart();
}

/// "Download" on the failed update: opens the release page of the version in the default browser (the fixed releases page
/// when no valid version is known). The address is built here; nothing comes from the page. A browser that does not open is an error.
#[tauri::command]
pub fn update_download_page(app: AppHandle) -> Result<(), String> {
    let waiting = pending_version();
    let version = waiting.unwrap_or_else(|| status_now().version);
    app.opener().open_url(download_url(&version), None::<&str>).map_err(|e| format!("Could not open the browser: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// Tests that touch PENDING or STATUS run one after the other.
    static SERIAL: Mutex<()> = Mutex::new(());
    fn serial() -> MutexGuard<'static, ()> {
        lock(&SERIAL)
    }

    #[test]
    fn version_is_strict_x_y_z() {
        for ok in ["1.0.2", "0.3.2", "10.20.30", "0.0.0"] {
            assert!(valid_version(ok), "{ok}");
        }
        for bad in ["", "1", "1.0", "1.0.2.3", "1.0.", ".0.2", "01.0.2", "1.0.2-beta", "v1.0.2", "1.0.2 ", "1.0.x", "1,0,2", "1.0.2/../..", "1.0.2?x=1", "1.0.2#a", "１.0.2", "1..2", "1.0.1234567890"] {
            assert!(!valid_version(bad), "{bad:?}");
        }
    }

    #[test]
    fn url_is_the_tag_page_not_latest() {
        assert_eq!(release_url("1.0.2").as_deref(), Some("https://github.com/saltycookie0001-glitch/mimi/releases/tag/v1.0.2"));
        assert!(release_url("1.0.2/../latest").is_none());
        assert!(release_url("latest").is_none());
        assert!(!release_url("1.0.2").unwrap().contains("latest"));
    }

    #[test]
    fn errors_map_to_four_kinds() {
        assert_eq!(classify(&Error::Network("Download request failed with status: 404 Not Found".into())), "unavailable"); // an HTTP status: the file is not there now
        assert_eq!(classify(&Error::ReleaseNotFound), "unavailable");
        assert_eq!(classify(&Error::SignatureUtf8("x".into())), "signature");
        assert_eq!(classify(&Error::Io(std::io::Error::other("no installer"))), "installer");
        assert_eq!(classify(&Error::TempDirNotOnSameMountPoint), "installer");
        assert_eq!(classify(&Error::EmptyEndpoints), "other");
        assert_eq!(classify(&Error::MissingSignedVersion), "signature");
        assert_eq!(classify(&Error::SignedVersionMismatch { signed: "1.0.1".into(), announced: "1.0.2".into() }), "signature");
        assert_eq!(classify(&Error::InvalidUpdaterFormat), "installer");
        assert_eq!(classify(&Error::TempDirNotFound), "installer");
    }

    #[test]
    fn download_falls_back_to_the_fixed_releases_page() {
        assert_eq!(download_url("1.0.2"), "https://github.com/saltycookie0001-glitch/mimi/releases/tag/v1.0.2");
        for bad in ["", "latest", "1.0", "1.0.2/../x", "1.0.2?a=b"] {
            assert_eq!(download_url(bad), "https://github.com/saltycookie0001-glitch/mimi/releases", "{bad:?}");
        }
    }

    #[test]
    fn percent_never_goes_back_or_repeats() {
        assert_eq!(next_pct(-1, 0, Some(1000)), Some(0));
        assert_eq!(next_pct(0, 5, Some(1000)), None);
        assert_eq!(next_pct(10, 500, Some(1000)), Some(50));
        assert_eq!(next_pct(50, 400, Some(1000)), None); // a smaller count does not move it back
        assert_eq!(next_pct(99, 5000, Some(1000)), Some(100)); // more bytes than announced: stops at 100
        assert_eq!(next_pct(100, 5000, Some(1000)), None);
        assert_eq!(next_pct(-1, 10, None), None);
        assert_eq!(next_pct(-1, 10, Some(0)), None);
    }

    #[test]
    fn the_busy_flag_is_freed_on_drop_and_when_the_task_panics() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        let b = Busy::take(&FLAG).expect("free");
        assert!(Busy::take(&FLAG).is_none(), "one at a time");
        drop(b);
        assert!(!FLAG.load(Ordering::SeqCst));
        let joined = tauri::async_runtime::block_on(async {
            let g = Busy::take(&FLAG).unwrap();
            tauri::async_runtime::spawn(async move {
                let _g = g;
                if FLAG.load(Ordering::SeqCst) {
                    panic!("the install task panics");
                }
            })
            .await
        });
        assert!(joined.is_err(), "a panic is a JoinError (the page gets kind other)");
        assert!(!FLAG.load(Ordering::SeqCst), "the flag is free again: Try again can start");
        assert!(Busy::take(&FLAG).is_some());
        FLAG.store(false, Ordering::SeqCst);
    }

    /// A local server that sends a few bytes and then stops: the read timeout ends the download as a network error, and a second try on a working server finishes.
    #[test]
    fn a_stalled_download_ends_as_network_and_try_again_works() {
        use std::io::{Read, Write};
        let stall = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let stall_addr = stall.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = stall.accept().unwrap();
            let _ = s.read(&mut [0u8; 1024]);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\nabcdefghij");
            std::thread::sleep(Duration::from_secs(4)); // sends nothing more
        });
        let good = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let good_addr = good.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = good.accept().unwrap();
            let _ = s.read(&mut [0u8; 1024]);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        });
        let fetch = |addr: std::net::SocketAddr| {
            tauri::async_runtime::block_on(async move {
                let client = tune(reqwest::ClientBuilder::new().no_proxy(), Duration::from_secs(2), Duration::from_millis(300)).build()?;
                let mut resp = client.get(format!("http://{addr}/")).send().await?;
                let mut got = 0;
                while let Some(c) = resp.chunk().await? {
                    got += c.len();
                }
                Ok::<usize, reqwest::Error>(got)
            })
        };
        let t = std::time::Instant::now();
        let e = fetch(stall_addr).unwrap_err();
        assert!(e.is_timeout(), "{e}");
        assert!(t.elapsed() < Duration::from_secs(3), "ends by the read timeout, not by the server");
        assert_eq!(classify(&Error::Reqwest(e)), "network");
        assert_eq!(fetch(good_addr).unwrap(), 5, "Try again on a working line finishes");
    }

    #[test]
    fn status_is_down_at_the_start_and_idle_when_up_to_date() {
        let _g = serial();
        set_status_to(Status { state: "fail", pct: 40, version: "1.0.1".into(), kind: "network", detail: "old failure".into() });
        begin_status("");
        {
            let s = status_now();
            assert_eq!((s.state, s.pct, s.kind, s.detail.as_str()), ("down", 0, "other", ""), "no old failure while the extra check runs");
        }
        idle_status();
        let s = status_now();
        assert_eq!((s.state, s.pct, s.detail.as_str(), s.version.as_str()), ("idle", 0, "", ""), "up to date: nothing runs");
    }

    #[test]
    fn a_retry_keeps_the_version_of_the_last_attempt() {
        assert_eq!(attempt_version(Some("1.0.3"), "1.0.2"), "1.0.3");
        assert_eq!(attempt_version(None, "1.0.3"), "1.0.3", "nothing waiting (the extra check runs): the old version stays");
        assert_eq!(attempt_version(None, ""), "");
    }

    #[test]
    fn the_end_of_an_attempt_with_nothing_to_install_is_told_to_the_page() {
        let src = include_str!("updater.rs");
        let none = src.find("Ok(None) => {").unwrap();
        let tail = &src[none..none + 520];
        assert!(tail.contains("idle_status()") && tail.contains("app.emit(\"update-ended\", \"none\")"), "{tail}");
        let some = &src[src.find("Ok(Some(_)) =>").unwrap()..none];
        assert!(some.contains("fail(app, &err)"), "a missing pending update after a check is a failure the page hears");
    }

    /// The REAL start of update_install (begin_attempt, the function the command calls) must finish: a thread with a timeout, so a deadlock fails in seconds.
    #[test]
    fn the_start_of_update_install_does_not_deadlock() {
        let _g = serial();
        set_status_to(Status { state: "fail", pct: 10, version: "1.0.3".into(), kind: "network", detail: "x".into() });
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            begin_attempt();
            let _ = tx.send(status_now());
        });
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(s) => assert_eq!((s.state, s.version.as_str(), s.detail.as_str()), ("down", "1.0.3", "")),
            Err(_) => {
                // a stuck thread keeps STATUS locked for good: end the run at once with a clear message instead of hanging the other tests
                use std::io::Write;
                let _ = std::io::stderr().write_all(b"DEADLOCK: begin_attempt (the start of update_install) did not finish in 5 s\n"); // not captured: the process ends next
                std::process::exit(101);
            }
        }
    }

    #[test]
    fn try_again_after_a_signature_or_404_failure_checks_again_first() {
        let fail = |kind| Status { state: "fail", pct: 40, version: "1.0.3".into(), kind, detail: String::new() };
        assert_eq!(plan_attempt(Some("1.0.3"), &fail("signature")), ("1.0.3".to_string(), true), "an old signature may be stale");
        assert_eq!(plan_attempt(Some("1.0.3"), &fail("unavailable")), ("1.0.3".to_string(), true), "a 404: the file address may be old");
        assert!(!plan_attempt(Some("1.0.3"), &fail("network")).1, "a line problem: the waiting update is fine");
        assert!(!plan_attempt(Some("1.0.3"), &fail("installer")).1);
        let idle = Status { state: "idle", pct: 0, version: String::new(), kind: "signature", detail: String::new() };
        assert!(!plan_attempt(Some("1.0.3"), &idle).1, "only a real failure of the last attempt counts");
        assert_eq!(plan_attempt(None, &fail("signature")).0, "1.0.3", "the version stays while the new check runs");
    }

    /// Every lock of PENDING and STATUS goes through the helpers, one statement at a time (see LOCK RULES): no guard held in a call that locks.
    #[test]
    fn every_lock_is_one_statement_through_the_helpers() {
        let src = include_str!("updater.rs");
        let body = &src[..src.find("#[cfg(test)]").unwrap()];
        for (i, l) in body.lines().enumerate() {
            let code = l.split("//").next().unwrap();
            if code.contains(".lock()") {
                assert!(code.contains("m.lock().unwrap_or_else"), "line {}: lock only inside the lock() helper: {l}", i + 1);
            }
        }
        let uses = |name: &str| body.lines().filter(|l| l.split("//").next().unwrap().contains(name)).count();
        // the old statement held the STATUS guard while begin_status locked STATUS again
        assert!(!body.contains("begin_status(&attempt_version("), "no nested call in begin_status(...)");
        assert!(uses("lock(&PENDING)") <= 3 && uses("lock(&STATUS)") <= 4, "new lock sites need a look at the rules");
    }

    #[test]
    fn timeouts_are_connect_15_and_read_30_seconds_and_no_total() {
        assert_eq!(CONNECT_TIMEOUT, Duration::from_secs(15));
        assert_eq!(READ_TIMEOUT, Duration::from_secs(30));
    }
}
