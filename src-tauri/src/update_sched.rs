//! When the background update check runs (updater.rs): a minute after start, then every 30 minutes, soon after the PC wakes up, and later after errors
//! (30 min, then 1 h at most). The checks only look: nobody installs by itself, the owner taps the button. Pure logic, so tests can drive the clock.

pub const FIRST: u64 = 60;
pub const INTERVAL: u64 = 30 * 60;
/// The thread wakes every TICK seconds. A gap much longer than that means the PC slept.
pub const TICK: u64 = 30;
pub const WAKE_GAP: u64 = 120;
/// After a wake-up the line may need a moment: check this many seconds later.
pub const SOON: u64 = 20;
/// A clock that moves back by less than this is only noise (time sync).
const BACK_GAP: u64 = 60;
const MAX_BACKOFF: u64 = 3600;
/// One check may take this long (connect and read have their own limits too); then the loop goes on without it.
pub const CHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

pub struct Sched {
    next_at: u64,
    last_tick: u64,
    fails: u32,
}

/// The wait after `fails` errors in a row: 30 min, then 1 h (the cap).
pub fn backoff(fails: u32) -> u64 {
    if fails == 0 {
        return INTERVAL;
    }
    (INTERVAL << (fails - 1).min(6)).min(MAX_BACKOFF)
}

impl Sched {
    pub fn new(now: u64) -> Self {
        Self { next_at: now + FIRST, last_tick: now, fails: 0 }
    }

    /// Call every TICK seconds with the wall clock. True: check now.
    pub fn tick(&mut self, now: u64) -> bool {
        let back = now + BACK_GAP < self.last_tick; // the clock was set back by more than a minute: a due time from the old clock may be far away
        let woke = now.saturating_sub(self.last_tick) > WAKE_GAP;
        self.last_tick = now;
        if back {
            self.next_at = now + INTERVAL;
        }
        if woke {
            self.next_at = if self.next_at <= now { now + SOON } else { self.next_at.min(now + SOON) }; // due while asleep: not at once, the line needs a moment
        }
        now >= self.next_at
    }

    /// A check ended: ok waits one interval, an error waits longer each time.
    pub fn done(&mut self, ok: bool, now: u64) {
        self.fails = if ok { 0 } else { self.fails.saturating_add(1) };
        self.next_at = now + backoff(self.fails);
        self.last_tick = now; // a slow check is not a sleep
    }

    /// A download or an install runs: look again after one interval.
    pub fn skip(&mut self, now: u64) {
        self.next_at = now + INTERVAL;
        self.last_tick = now;
    }
}

/// The result of one check from the task that ran it: false after an error, a panic (the sender is dropped) or the time limit.
pub fn wait_check(rx: &std::sync::mpsc::Receiver<bool>, limit: std::time::Duration) -> bool {
    rx.recv_timeout(limit).unwrap_or(false)
}

/// What the page is told after a check.
#[derive(Debug, PartialEq)]
pub enum Announce {
    Ready,
    None,
    Quiet,
}

/// A check the owner asked for always answers. A background check tells the page only about a change: a version it has not announced yet (once per version per run),
/// or that the announced update is gone. The menu button stays from the first announcement.
pub fn announce(background: bool, announced: Option<&str>, found: Option<&str>) -> Announce {
    match (found, background) {
        (Some(_), false) => Announce::Ready,
        (Some(v), true) if announced != Some(v) => Announce::Ready,
        (Some(_), true) => Announce::Quiet,
        (None, false) => Announce::None,
        (None, true) if announced.is_some() => Announce::None,
        (None, true) => Announce::Quiet,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ticks every TICK seconds after `from` up to `to`; the time of the first tick that says "check", if any.
    fn first_due(s: &mut Sched, from: u64, to: u64) -> Option<u64> {
        let mut t = from;
        while t < to {
            t += TICK;
            if s.tick(t) {
                return Some(t);
            }
        }
        None
    }

    #[test]
    fn the_first_check_is_a_minute_after_start_then_every_30_minutes() {
        let mut s = Sched::new(1000);
        assert_eq!(first_due(&mut s, 1000, 5000), Some(1060));
        s.done(true, 1060);
        assert_eq!(first_due(&mut s, 1060, 1060 + INTERVAL + 100), Some(1060 + INTERVAL));
    }

    #[test]
    fn errors_back_off_and_a_good_check_resets() {
        assert_eq!([0, 1, 2, 3, 4, 5, 40].map(backoff), [1800, 1800, 3600, 3600, 3600, 3600, 3600]);
        let mut s = Sched::new(0);
        assert!(first_due(&mut s, 0, 100).is_some());
        s.done(false, 90);
        s.done(false, 90); // two errors: the wait is 1 h
        let due = first_due(&mut s, 90, 90 + 7200).unwrap();
        assert!((90 + 3600..90 + 3600 + TICK).contains(&due), "{due}");
        s.done(true, due);
        assert_eq!(first_due(&mut s, due, due + 4000), Some(due + 1800));
    }

    #[test]
    fn a_wake_up_checks_soon_even_after_errors_but_not_at_once() {
        let mut s = Sched::new(0);
        s.done(false, 0);
        s.done(false, 0);
        s.done(false, 0); // the next check would be in 2 hours
        s.last_tick = 1000;
        let woke = 1000 + 8 * 3600; // the PC slept 8 hours (the check was due during the sleep)
        assert!(!s.tick(woke), "not at once: the line needs a moment");
        assert!(s.tick(woke + SOON));
        let mut t = Sched::new(0);
        t.done(false, 0);
        t.done(false, 0);
        t.done(false, 0);
        t.last_tick = 1000;
        assert!(!t.tick(1000 + 400)); // slept 400 s: the check at 7200 is pulled forward
        assert!(t.tick(1000 + 400 + SOON));
    }

    #[test]
    fn a_clock_set_back_waits_one_interval_from_the_new_time() {
        let mut s = Sched::new(100_000);
        s.done(false, 100_000);
        s.done(false, 100_000); // the next check is at 103600 by the old clock
        s.last_tick = 100_030;
        assert!(!s.tick(50_000), "the clock went back a day");
        assert_eq!(first_due(&mut s, 50_000, 50_000 + INTERVAL + 100), Some(50_000 + INTERVAL));
    }

    #[test]
    fn a_slow_check_is_not_read_as_a_wake_up() {
        let mut s = Sched::new(0);
        assert_eq!(first_due(&mut s, 0, 100), Some(60));
        s.done(true, 400); // the check took 340 s
        assert_eq!(first_due(&mut s, 400, 400 + INTERVAL + 100), Some(400 + INTERVAL));
        let mut s = Sched::new(0);
        assert_eq!(first_due(&mut s, 0, 100), Some(60));
        s.skip(400);
        assert_eq!(first_due(&mut s, 400, 400 + INTERVAL + 100), Some(400 + INTERVAL));
    }

    #[test]
    fn a_clock_that_moves_back_a_little_is_noise() {
        let mut s = Sched::new(0);
        s.done(true, 1000); // next at 2800
        assert!(!s.tick(950), "50 s back: noise");
        assert_eq!(first_due(&mut s, 950, 4000), Some(2810));
        let mut s = Sched::new(0);
        s.done(true, 1000);
        assert!(!s.tick(930), "70 s back: the clock was set");
        assert_eq!(first_due(&mut s, 930, 4000), Some(930 + INTERVAL));
    }

    #[test]
    fn a_panic_or_a_hang_of_one_check_does_not_end_the_loop() {
        use std::sync::mpsc;
        use std::time::Duration;
        let (tx, rx) = mpsc::channel::<bool>();
        tx.send(true).unwrap();
        assert!(wait_check(&rx, Duration::from_secs(1)));
        let (tx, rx) = mpsc::channel::<bool>();
        let t = std::thread::spawn(move || {
            let _keep = tx;
            panic!("the check panicked");
        });
        assert!(!wait_check(&rx, Duration::from_secs(5)), "a dropped sender is an error, not a hang");
        assert!(t.join().is_err());
        let (_tx, rx) = mpsc::channel::<bool>();
        assert!(!wait_check(&rx, Duration::from_millis(20)), "a check that never ends times out");
    }

    #[test]
    fn a_busy_install_waits_one_interval() {
        let mut s = Sched::new(0);
        assert_eq!(first_due(&mut s, 0, 100), Some(60));
        s.skip(60);
        assert_eq!(first_due(&mut s, 60, 60 + INTERVAL + 100), Some(60 + INTERVAL));
    }

    #[test]
    fn the_same_version_is_announced_once_but_the_owner_always_gets_an_answer() {
        assert_eq!(announce(true, None, Some("1.1.0")), Announce::Ready);
        assert_eq!(announce(true, Some("1.1.0"), Some("1.1.0")), Announce::Quiet);
        assert_eq!(announce(true, Some("1.1.0"), Some("1.1.1")), Announce::Ready);
        assert_eq!(announce(false, Some("1.1.0"), Some("1.1.0")), Announce::Ready);
        assert_eq!(announce(false, None, None), Announce::None);
        assert_eq!(announce(true, None, None), Announce::Quiet);
        assert_eq!(announce(true, Some("1.1.0"), None), Announce::None);
    }

    #[test]
    fn the_thread_checks_in_the_background_and_never_installs() {
        let src = include_str!("updater.rs");
        assert!(src.contains("check_inner(&a, true)") && !src.contains("6 * 3600") && src.contains("sched::wait_check(&rx, sched::CHECK_TIMEOUT)"));
        assert!(src.contains("task.abort()"), "a hung check is stopped; only the check, never an install (an install runs in update_install)");
        assert!(src.contains("INSTALLING.load(Ordering::SeqCst)"), "no check while a download or an install runs");
    }
}
