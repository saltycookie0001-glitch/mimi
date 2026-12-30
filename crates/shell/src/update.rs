//! In-app updates from GitHub Releases, for the Tauri app's latest.json, endpoint and v2 key.
//! Ported from the app's updater.rs and tauri-plugin-updater 2.14.1. Nothing installs by itself: [`schedule`] only
//! looks, and [`Updater::install`] runs on the owner's tap.
//!
//! Stricter than the plugin: the version must be higher; every address is on GitHub and https; the signature must name
//! the same version (latest.json itself is not signed); sizes are capped; the file is checked again while it is held
//! read-only for the launch.

use std::ffi::OsString;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

mod install;
mod net;
mod release;
mod rules;
pub mod schedule;

pub use install::installer_params;
pub use release::{Release, download_url, release_url, valid_version};
pub use rules::{ENDPOINT, PUBKEY, Rules};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The line failed or stalled.
    Network(String),
    /// The server answered, but the file is not there.
    Unavailable(String),
    /// Not signed by Mimi's key, or signed for another version.
    Signature(String),
    /// An address outside the allowed hosts.
    Host(String),
    /// Bigger than Mimi accepts.
    TooLarge,
    /// The installer could not be saved or started.
    Installer(String),
    /// A download already runs.
    Busy,
    /// Nothing newer to install.
    UpToDate,
    Other(String),
}

impl Error {
    /// The page's five kinds of failure, plus "busy" and "none".
    pub fn kind(&self) -> &'static str {
        match self {
            Error::Network(_) => "network",
            Error::Unavailable(_) => "unavailable",
            Error::Signature(_) => "signature",
            Error::Installer(_) => "installer",
            Error::Busy => "busy",
            Error::UpToDate => "none",
            Error::Host(_) | Error::TooLarge | Error::Other(_) => "other",
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Network(s) | Error::Unavailable(s) | Error::Signature(s) | Error::Installer(s) | Error::Other(s) => f.write_str(s),
            Error::Host(s) => write!(f, "The update points at an address that is not allowed: {s}"),
            Error::TooLarge => f.write_str("The update file is too large."),
            Error::Busy => f.write_str("The update is already installing."),
            Error::UpToDate => f.write_str("Mimi is up to date."),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Downloading,
    Installing,
    Failed,
}

/// The download that runs, or how the last one ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    /// 0..100, or -1 when the size is unknown.
    pub pct: i64,
    pub version: String,
    /// [`Error::kind`] of the failure.
    pub kind: &'static str,
    pub detail: String,
}

/// What [`Updater::install`] tells while it works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// A new whole percent, or -1 once when the size is unknown.
    Percent(i64),
    /// The download is done; the check and the installer follow.
    Installing,
}

/// The next whole percent to tell, or None: the number never goes back and never repeats within one attempt.
pub fn next_pct(last: i64, got: u64, total: Option<u64>) -> Option<i64> {
    let t = total.filter(|t| *t > 0)?;
    let pct = (got.saturating_mul(100) / t).min(100) as i64;
    (pct > last).then_some(pct)
}

type Launch = Box<dyn Fn(&Path, &std::ffi::OsStr) -> Result<(), String> + Send + Sync>;

#[derive(Default)]
struct State {
    pending: Option<Release>,
    announced: Option<String>,
    status: Status,
}

pub struct Updater {
    rules: Rules,
    current: String,
    args: Vec<OsString>,
    launch: Launch,
    // LOCK RULE: locked through `state()` only, for one statement: never across a call that locks, a request or a callback.
    state: Mutex<State>,
    busy: AtomicBool,
}

/// Frees the "one install at a time" flag after a failed attempt, also after a panic.
struct Busy<'a>(&'a AtomicBool);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl Updater {
    /// For Mimi's releases. `current_version` is the product version (x.y.z) of the running app, NOT a crate version:
    /// a too low value offers an older Tauri Mimi as an update.
    pub fn new(current_version: &str) -> Result<Updater, Error> {
        Self::with(Rules::mimi(), current_version, std::env::args_os().skip(1).collect(), Box::new(install::launch))
    }

    fn with(rules: Rules, current_version: &str, args: Vec<OsString>, launch: Launch) -> Result<Updater, Error> {
        if !valid_version(current_version) {
            return Err(Error::Other(format!("bad current version {current_version:?}")));
        }
        Ok(Updater { rules, current: current_version.into(), args, launch, state: Mutex::default(), busy: AtomicBool::new(false) })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn current_version(&self) -> &str {
        &self.current
    }

    /// The waiting update's version.
    pub fn pending(&self) -> Option<String> {
        self.state().pending.as_ref().map(|r| r.version.clone())
    }

    pub fn status(&self) -> Status {
        self.state().status.clone()
    }

    pub fn installing(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    /// The release page for the "Download" button: the version's tag page, else the releases page.
    pub fn download_page(&self) -> String {
        download_url(&self.pending().unwrap_or_else(|| self.status().version))
    }

    fn fetch_release(&self) -> Result<Option<Release>, Error> {
        let bytes = net::fetch(&self.rules, &self.rules.endpoint, self.rules.max_manifest, Some(self.rules.check_limit), &mut |_, _| {})?;
        release::newer(&bytes, &self.current, &self.rules.download_prefix)
    }

    /// Checks now (blocks: not on the window's thread, and not inside an async runtime). Returns the new version, or
    /// None when Mimi is up to date. A found update waits for [`Self::install`].
    pub fn check(&self) -> Result<Option<String>, Error> {
        let found = self.fetch_release()?;
        let version = found.as_ref().map(|r| r.version.clone());
        self.state().pending = found;
        self.state().announced = version.clone();
        Ok(version)
    }

    /// Downloads, checks and starts the installer (blocks). After Ok the installer runs: **the host must quit now**
    /// (its exit duties first); the installer replaces the exe and starts Mimi again.
    pub fn install(&self, mut on: impl FnMut(Progress)) -> Result<(), Error> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err(Error::Busy);
        }
        let busy = Busy(&self.busy);
        self.begin();
        let result = catch_unwind(AssertUnwindSafe(|| self.run(&mut on))).unwrap_or_else(|_| Err(Error::Other("The update task stopped.".into())));
        match &result {
            // the installer runs: the flag stays set until the host quits, so a second tap starts no second installer
            Ok(()) => std::mem::forget(busy),
            Err(Error::UpToDate) => self.state().status = Status::default(),
            Err(e) => {
                let (kind, detail) = (e.kind(), e.to_string());
                let mut s = self.state();
                (s.status.phase, s.status.kind, s.status.detail) = (Phase::Failed, kind, detail);
            }
        }
        result
    }

    /// The status of a new attempt. After a "signature" or "unavailable" failure the kept release may be stale
    /// (an old latest.json), so it is dropped and the attempt checks again.
    fn begin(&self) {
        let last = self.status();
        if last.phase == Phase::Failed && matches!(last.kind, "signature" | "unavailable") {
            self.state().pending = None;
        }
        let version = self.pending().unwrap_or(last.version);
        self.state().status = Status { phase: Phase::Downloading, version, ..Status::default() };
    }

    fn run(&self, on: &mut dyn FnMut(Progress)) -> Result<(), Error> {
        if self.pending().is_none() {
            self.check()?;
        }
        let release = self.state().pending.clone().ok_or(Error::UpToDate)?;
        self.state().status.version = release.version.clone();
        let (mut last, mut unknown) = (-1i64, false);
        let bytes = net::fetch(&self.rules, &release.url, self.rules.max_installer, None, &mut |got, total| {
            let pct = if total.is_none_or(|t| t == 0) {
                if std::mem::replace(&mut unknown, true) {
                    return;
                }
                -1
            } else {
                match next_pct(last, got, total) {
                    Some(p) => {
                        last = p;
                        p
                    }
                    None => return,
                }
            };
            self.state().status.pct = pct;
            on(Progress::Percent(pct));
        })?;
        {
            let mut s = self.state();
            (s.status.phase, s.status.pct) = (Phase::Installing, 100);
        }
        on(Progress::Installing);
        release::verify(&bytes, &release.signature, &self.rules.pubkey, &release.version)?;
        if !bytes.starts_with(b"MZ") {
            return Err(Error::Installer("The update is not a Windows installer.".into()));
        }
        let path: PathBuf = install::save(&self.rules.temp, &release.version, &bytes)?;
        let started = install::run_checked(&self.rules, &release, &path, &installer_params(&self.args), &self.launch);
        if started.is_err() {
            install::discard(&path);
        }
        started
    }
}

#[cfg(test)]
mod tests;
