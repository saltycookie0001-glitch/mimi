//! The background check: a minute after start, every 30 minutes, soon after the PC wakes, later after errors
//! (`mimi_core::update_sched`). It only looks and tells the host; nothing installs by itself.

use super::{Error, Updater};
use mimi_core::update_sched::{Announce, Sched, TICK, announce};
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// A version not told before waits for a tap.
    Ready(String),
    /// The told version is gone.
    None,
}

/// Dropping it stops the thread.
pub struct Schedule(Option<Sender<()>>);

impl Updater {
    /// A background check: what to tell, if anything.
    pub(super) fn background(&self) -> Result<Option<Notice>, Error> {
        let found = self.fetch_release()?;
        let version = found.as_ref().map(|r| r.version.clone());
        self.state().pending = found;
        let was = self.state().announced.clone();
        let notice = match (announce(true, was.as_deref(), version.as_deref()), &version) {
            (Announce::Ready, Some(v)) => Some(Notice::Ready(v.clone())),
            (Announce::None, _) => Some(Notice::None),
            _ => None,
        };
        self.state().announced = version;
        Ok(notice)
    }
}

/// One turn of the loop at wall-clock second `now`.
pub(super) fn turn(sched: &mut Sched, updater: &Updater, on: &dyn Fn(Notice), now: impl Fn() -> u64) {
    if !sched.tick(now()) {
        return;
    }
    if updater.installing() {
        sched.skip(now());
        return;
    }
    // Offline or GitHub down: quiet, and the next try comes later. A panic ends only this check.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| updater.background()));
    let ok = matches!(result, Ok(Ok(_)));
    if let Ok(Ok(Some(notice))) = result {
        on(notice);
    }
    sched.done(ok, now());
}

/// Starts the checks. Debug builds never check (a dev build has no installer to replace): then this returns None.
/// `on` runs on the schedule thread and must only queue.
pub fn spawn(updater: Arc<Updater>, on: impl Fn(Notice) + Send + 'static) -> Option<Schedule> {
    if cfg!(debug_assertions) {
        return None;
    }
    let (stop, stopped) = channel::<()>();
    std::thread::Builder::new()
        .name("mimi-update".into())
        .spawn(move || {
            let wall = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let mut sched = Sched::new(wall());
            while stopped.recv_timeout(Duration::from_secs(TICK)) == Err(RecvTimeoutError::Timeout) {
                turn(&mut sched, &updater, &on, wall);
            }
        })
        .ok()?;
    Some(Schedule(Some(stop)))
}

impl Drop for Schedule {
    fn drop(&mut self) {
        self.0.take(); // the thread sees the closed channel
    }
}
