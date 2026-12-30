//! PC moods: how busy the PC is, so Mimi can look strained (CPU) or tired (RAM). One thread, one look every 3 s,
//! and only while the Settings switch is on. It tells the page when the mood changes, never the raw readings in a loop.
//! ponytail: no temperature (the thermal-zone counter is missing on many PCs and needs a fiddly counter API).
//! Upgrade: add a PDH read of "Thermal Zone Information" and treat 85 C as strained too.

use crate::events::{Emit, send};
use serde::Serialize;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Off until the page sends its Settings choice at start.
static ENABLED: AtomicBool = AtomicBool::new(false);
static LAST: Mutex<Option<Payload>> = Mutex::new(None);

const LOOP: Duration = Duration::from_secs(3);
const STRAIN_ON: u8 = 85;
const STRAIN_OFF: u8 = 70;
const HOLD_S: u64 = 20;
const TIRED_ON: u8 = 90;
const TIRED_OFF: u8 = 85;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Mood {
    strained: bool,
    tired: bool,
    /// Since when (seconds) the CPU has been above STRAIN_ON / below STRAIN_OFF without a break.
    high_since: Option<u64>,
    low_since: Option<u64>,
}

/// The mood after one look. CPU needs 20 s above 85% to strain and 20 s below 70% to relax; RAM tires at 90% and rests below 85%.
fn next(m: Mood, cpu: u8, ram: u8, now: u64) -> Mood {
    let mut n = m;
    n.tired = if ram >= TIRED_ON {
        true
    } else if ram < TIRED_OFF {
        false
    } else {
        m.tired
    };
    if cpu >= STRAIN_ON {
        n.low_since = None;
        let since = *n.high_since.get_or_insert(now);
        if now - since >= HOLD_S {
            n.strained = true;
        }
    } else if cpu < STRAIN_OFF {
        n.high_since = None;
        let since = *n.low_since.get_or_insert(now);
        if now - since >= HOLD_S {
            n.strained = false;
        }
    } else {
        n.high_since = None; // in between: a short high run does not count, a strained Mimi stays strained
        n.low_since = None;
    }
    n
}

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Payload {
    cpu: u8,
    ram: u8,
    strained: bool,
    tired: bool,
}

pub fn pc_enable(on: bool) {
    ENABLED.store(on, Ordering::SeqCst);
    if !on {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// The last look (None while off or before the first one): the page asks at start, events before it loaded are lost.
pub fn pc_now() -> Option<Payload> {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[cfg(windows)]
pub(crate) mod sys {
    use w62::Win32::Foundation::FILETIME;
    use w62::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use w62::Win32::System::Threading::GetSystemTimes;

    fn t(f: FILETIME) -> u64 {
        (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
    }

    /// (idle, busy) CPU time so far, in 100 ns units.
    pub fn cpu_times() -> Option<(u64, u64)> {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        // SAFETY: three valid out-structures.
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        // kernel time includes idle time
        Some((t(idle), t(kernel) + t(user) - t(idle)))
    }

    pub fn ram_percent() -> Option<u8> {
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: valid out-structure with its length set.
        unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
        Some(m.dwMemoryLoad.min(100) as u8)
    }
}

#[cfg(not(windows))]
pub(crate) mod sys {
    pub fn cpu_times() -> Option<(u64, u64)> {
        None
    }
    pub fn ram_percent() -> Option<u8> {
        None
    }
}

/// CPU percent between two readings; None when no time passed.
pub(crate) fn cpu_percent(a: (u64, u64), b: (u64, u64)) -> Option<u8> {
    let (idle, busy) = (b.0.saturating_sub(a.0), b.1.saturating_sub(a.1));
    let total = idle + busy;
    (total > 0).then(|| (busy * 100 / total).min(100) as u8)
}

/// Tell the page when the mood changes, and while a mood lasts when the numbers in its hover text moved 5 points or more.
fn should_emit(shown: Option<(bool, bool, u8, u8)>, p: &Payload) -> bool {
    let Some((s, t, cpu, ram)) = shown else { return true };
    (s, t) != (p.strained, p.tired) || ((p.strained || p.tired) && (cpu.abs_diff(p.cpu) >= 5 || ram.abs_diff(p.ram) >= 5))
}

pub fn spawn(emit: Emit) {
    std::thread::spawn(move || {
        let start = Instant::now();
        let mut prev: Option<(u64, u64)> = None;
        let mut mood = Mood::default();
        let mut last_look: Option<Instant> = None;
        let mut shown: Option<(bool, bool, u8, u8)> = None; // what the page last heard
        loop {
            std::thread::sleep(LOOP);
            if !ENABLED.load(Ordering::SeqCst) {
                (prev, mood, shown) = (None, Mood::default(), None);
                *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
                continue;
            }
            let now_t = Instant::now();
            let jumped = last_look.is_some_and(|l| now_t.duration_since(l) > Duration::from_secs(30)); // the PC slept
            last_look = Some(now_t);
            let Some(cur) = sys::cpu_times() else { continue };
            let before = prev.replace(cur);
            let (Some(before), Some(ram)) = (before, sys::ram_percent()) else { continue };
            if jumped {
                mood = Mood::default();
                continue;
            }
            let Some(cpu) = cpu_percent(before, cur) else { continue };
            mood = next(mood, cpu, ram, start.elapsed().as_secs());
            let p = Payload { cpu, ram, strained: mood.strained, tired: mood.tired };
            if !ENABLED.load(Ordering::SeqCst) {
                continue; // switched off while we were reading
            }
            *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.clone());
            if should_emit(shown, &p) {
                shown = Some((p.strained, p.tired, p.cpu, p.ram));
                send(&emit, "pc", &p);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pc_event_has_the_apps_shape() {
        let (emit, seen) = crate::events::recorder();
        crate::events::send(&emit, "pc", &Payload { cpu: 1, ram: 2, strained: true, tired: false });
        assert_eq!(seen(), [r#"pc {"cpu":1,"ram":2,"strained":true,"tired":false}"#]);
    }

    fn run(m: Mood, cpu: u8, ram: u8, from: u64, to: u64) -> Mood {
        (from..=to).step_by(3).fold(m, |m, t| next(m, cpu, ram, t))
    }

    #[test]
    fn strain_needs_twenty_seconds_each_way() {
        let m = run(Mood::default(), 95, 40, 0, 18);
        assert!(!m.strained, "18 s is a spike");
        let m = run(m, 95, 40, 21, 21);
        assert!(m.strained, "21 s of load");
        let m = run(m, 75, 40, 24, 60);
        assert!(m.strained, "between 70% and 85% keeps it");
        let m = run(m, 40, 40, 63, 78);
        assert!(m.strained, "not yet relaxed");
        let m = run(m, 40, 40, 81, 90);
        assert!(!m.strained, "20 s calm");
    }

    #[test]
    fn a_dip_restarts_the_count() {
        let m = run(Mood::default(), 95, 40, 0, 15);
        let m = next(m, 80, 40, 18); // dip into the band
        let m = run(m, 95, 40, 21, 36);
        assert!(!m.strained, "the 20 s started again at 21");
        assert!(run(m, 95, 40, 39, 42).strained);
    }

    #[test]
    fn tired_has_its_own_band() {
        let m = next(Mood::default(), 10, 90, 0);
        assert!(m.tired);
        assert!(next(m, 10, 87, 3).tired, "87% is inside the band");
        assert!(!next(m, 10, 84, 3).tired);
        assert!(!next(Mood::default(), 10, 89, 0).tired);
    }

    #[test]
    fn the_page_hears_changes_and_big_moves_during_a_mood() {
        let p = |s, t, cpu, ram| Payload { cpu, ram, strained: s, tired: t };
        assert!(should_emit(None, &p(false, false, 5, 5)), "first look");
        assert!(!should_emit(Some((false, false, 5, 5)), &p(false, false, 90, 50)), "calm: only changes count");
        assert!(should_emit(Some((false, false, 5, 5)), &p(true, false, 90, 50)));
        assert!(!should_emit(Some((true, false, 90, 50)), &p(true, false, 93, 52)));
        assert!(should_emit(Some((true, false, 90, 50)), &p(true, false, 100, 50)), "the hover text would be 10 points off");
    }

    #[test]
    fn cpu_percent_from_two_readings() {
        assert_eq!(cpu_percent((100, 100), (300, 300)), Some(50));
        assert_eq!(cpu_percent((0, 0), (0, 100)), Some(100));
        assert_eq!(cpu_percent((5, 5), (5, 5)), None);
        assert_eq!(cpu_percent((100, 100), (50, 50)), None, "a counter that went back");
    }
}
