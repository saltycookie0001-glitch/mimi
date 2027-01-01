//! Which strip the closed Mimi shows, its words and when they change next (mimi-1.2 strip-util.ts, strip.ts).
//! Pure: no windows and no core calls. STRIPS.md has the rules.

use mimi_core::alarms::Alarm;
use std::sync::Arc;

/// The volume strip stays this long after the last change.
pub const VOLUME_MS: i64 = 2000;

/// The alarm that the strip counts down to.
#[derive(Clone, PartialEq, Debug)]
pub struct Soon {
    pub label: String,
    pub at: i64,
}

/// In its "soon" (10 min) or "near" (2 min, or snoozed) stage and on: the earliest. A ring is the alarm panel's job.
pub fn soon(list: &[Alarm]) -> Option<Soon> {
    list.iter().filter(|a| !a.off && matches!(a.stage, 1 | 2)).min_by_key(|a| a.at).map(|a| Soon { label: a.label.clone(), at: a.at })
}

/// What the strip is about, small enough to compare at every turn: the words are made only when it changes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    /// Its time, and the whole minutes left (0: less than one).
    Alarm {
        at: i64,
        minutes: i64,
    },
    /// The seconds left and the minutes of the round.
    Timer {
        seconds: i64,
        length: u32,
    },
    Volume {
        percent: u8,
    },
    /// A new number each time the title or the cover changes.
    Music {
        song: u32,
    },
}

/// A text on one line: a line break must not push anything out.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The title that the music strip shows: only while a song with a name plays.
pub fn song(title: &str, playing: bool) -> Option<String> {
    Some(one_line(title)).filter(|t| playing && !t.is_empty())
}

/// The strip to show now, and the ms until it reads differently (None: only an event changes it).
/// Priority: alarm, timer, volume, music. `round`: (end, minutes). `volume`: (percent, shows until). Times are Unix ms.
/// `music`: the song's number while one plays.
pub fn pick(soon: Option<&Soon>, round: Option<(i64, u32)>, volume: Option<(u8, i64)>, music: Option<u32>, now: i64) -> Option<(Pick, Option<i64>)> {
    if let Some(a) = soon {
        let left = a.at - now;
        // "<1m" starts just under a minute; "2m" becomes "1m" at exactly one minute, and so on.
        let next = if left == 60_000 { 1 } else { (left - 1) % 60_000 + 1 };
        let (minutes, next) = if left < 60_000 { (0, None) } else { ((left + 59_999) / 60_000, Some(next)) };
        return Some((Pick::Alarm { at: a.at, minutes }, next));
    }
    if let Some((end, length)) = round.filter(|r| r.0 > now) {
        let left = end - now;
        return Some((Pick::Timer { seconds: (left + 999) / 1000, length }, Some((left - 1) % 1000 + 1)));
    }
    if let Some((percent, until)) = volume.filter(|v| v.1 > now) {
        return Some((Pick::Volume { percent }, Some(until - now)));
    }
    music.map(|song| (Pick::Music { song }, None))
}

/// The words of a strip.
#[derive(Clone, PartialEq, Debug)]
pub enum View {
    Alarm {
        label: String,
        clock: String,
        left: String,
    },
    Timer {
        title: &'static str,
        of: String,
        left: String,
    },
    Volume {
        percent: u8,
    },
    /// `cover`: premultiplied BGRA, `COVER_PX` square; None: no picture.
    Music {
        title: String,
        cover: Option<Arc<[u8]>>,
    },
}

/// The side of a decoded cover, in its own pixels (22 logical px, up to 290 % scale).
pub const COVER_PX: u32 = 64;

/// "Focus", "of {t}", less than a minute, "{n}m": EN, RU, AZ (mimi-1.2 i18n).
const WORDS: [[&str; 4]; 3] = [["Focus", "of {t}", "<1m", "{n}m"], ["Фокус", "из {t}", "<1м", "{n}м"], ["Fokus", "cəmi {t}", "<1 dəq", "{n} dəq"]];

/// "12:40" from seconds; minutes may pass 59.
pub fn clock(seconds: i64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

/// `lang`: 0 EN, 1 RU, 2 AZ. `label` is the alarm's name or the song's title; `at_clock` belongs to the alarm.
pub fn view(pick: Pick, lang: usize, label: &str, at_clock: impl FnOnce(i64) -> String) -> View {
    let [focus, of, less, minutes] = WORDS[lang.min(2)];
    match pick {
        Pick::Alarm { at, minutes: n } => {
            let left = if n == 0 { less.to_owned() } else { minutes.replace("{n}", &n.to_string()) };
            View::Alarm { label: one_line(label), clock: at_clock(at), left }
        }
        Pick::Timer { seconds, length } => View::Timer { title: focus, of: of.replace("{t}", &clock(i64::from(length) * 60)), left: clock(seconds) },
        Pick::Volume { percent } => View::Volume { percent },
        Pick::Music { .. } => View::Music { title: one_line(label), cover: None },
    }
}

/// A strip fault is tried again after this long, this often in one run.
const RETRY_SECS: f64 = 60.0;
const RETRIES: u8 = 3;

/// When to try the strips again after a fault. Without a fault it asks for no wake.
#[derive(Default)]
pub struct Retry {
    at: Option<f64>,
    used: u8,
}

impl Retry {
    /// True: mend the strips now.
    pub fn now(&mut self, broken: bool, now: f64) -> bool {
        if !broken || self.at.is_none_or(|at| now < at) {
            return false;
        }
        (self.at, self.used) = (None, self.used + 1);
        true
    }

    /// The time of the next try, if one is left.
    pub fn due(&mut self, broken: bool, now: f64) -> Option<f64> {
        if broken && self.used < RETRIES {
            self.at.get_or_insert(now + RETRY_SECS);
        }
        self.at.filter(|_| broken)
    }
}

/// The widest countdown of this language, for a chip that does not change its size.
pub fn widest_left(lang: usize) -> [String; 2] {
    let [_, _, less, minutes] = WORDS[lang.min(2)];
    [less.to_owned(), minutes.replace("{n}", "10")]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alarm(label: &str, at: i64, stage: u8, off: bool) -> Alarm {
        Alarm { id: label.into(), label: label.into(), at, stage, off, ..Default::default() }
    }

    #[test]
    fn the_earliest_warned_alarm_that_is_on_has_the_strip() {
        let list = [alarm("far", 900, 0, false), alarm("late", 500, 1, false), alarm("off", 100, 2, true), alarm("ring", 50, 3, false), alarm("near", 300, 2, false)];
        assert_eq!(soon(&list).unwrap().label, "near");
        assert_eq!(soon(&list[..1]), None);
    }

    #[test]
    fn music_shows_while_it_plays_and_goes_on_pause_or_stop() {
        let shown = |title, playing| pick(None, None, None, song(title, playing).map(|_| 1), 0).is_some();
        assert!(shown("Song", true));
        assert!(!shown("Song", false), "paused");
        assert!(!shown("  ", true), "no name");
        assert_eq!(song(" Paper\n Lanterns ", true).as_deref(), Some("Paper Lanterns"));
    }

    #[test]
    fn alarm_before_timer_before_volume_before_music() {
        let a = Soon { label: "x".into(), at: 600_000 };
        let (round, volume) = (Some((90_000, 25)), Some((40, 2000)));
        assert!(matches!(pick(Some(&a), round, volume, Some(1), 0), Some((Pick::Alarm { minutes: 10, .. }, _))));
        assert_eq!(pick(None, round, volume, Some(1), 0), Some((Pick::Timer { seconds: 90, length: 25 }, Some(1000))));
        assert_eq!(pick(None, None, volume, Some(1), 500), Some((Pick::Volume { percent: 40 }, Some(1500))));
        // Both over: nothing.
        assert_eq!(pick(None, Some((90_000, 25)), volume, None, 90_000), None);
        // Music comes last, and asks for no wake.
        assert_eq!(pick(None, Some((90_000, 25)), volume, Some(1), 90_000), Some((Pick::Music { song: 1 }, None)));
    }

    /// The wait ends exactly where the words change: never early enough to spin, never late.
    #[test]
    fn the_wait_is_the_time_to_the_next_change() {
        for now in [0i64, 1, 999, 1000, 4_321, 59_999, 60_000, 60_001, 124_000, 179_999] {
            let a = Soon { label: "x".into(), at: 180_000 };
            for (soon, round) in [(Some(&a), None), (None, Some((180_000, 3)))] {
                let Some((first, Some(wait))) = pick(soon, round, None, None, now) else { continue };
                assert!(wait > 0);
                let at = |t| pick(soon, round, None, None, t).map(|p| p.0);
                assert_eq!(at(now + wait - 1), Some(first), "{now} {wait}");
                assert_ne!(at(now + wait), Some(first), "{now} {wait}");
            }
        }
    }

    #[test]
    fn a_fault_is_tried_again_after_a_minute_three_times() {
        let mut r = Retry::default();
        assert_eq!((r.due(false, 0.0), r.now(false, 100.0)), (None, false));
        let mut now = 10.0;
        for _ in 0..3 {
            assert_eq!(r.due(true, now), Some(now + 60.0));
            // Later turns do not push the time out.
            assert_eq!(r.due(true, now + 30.0), Some(now + 60.0));
            assert!(!r.now(true, now + 59.9));
            assert!(r.now(true, now + 60.0));
            now += 100.0;
        }
        assert_eq!((r.due(true, now), r.now(true, now + 60.0)), (None, false));
    }

    #[test]
    fn words_of_the_three_languages() {
        let soon = Pick::Alarm { at: 1, minutes: 9 };
        assert_eq!(view(soon, 2, " Tea\ntime ", |_| "15:25".into()), View::Alarm { label: "Tea time".into(), clock: "15:25".into(), left: "9 dəq".into() });
        assert_eq!(view(Pick::Alarm { at: 1, minutes: 0 }, 1, "a", |_| String::new()), View::Alarm { label: "a".into(), clock: String::new(), left: "<1м".into() });
        assert_eq!(view(Pick::Timer { seconds: 1475, length: 25 }, 0, "", |_| String::new()), View::Timer { title: "Focus", of: "of 25:00".into(), left: "24:35".into() });
    }
}
