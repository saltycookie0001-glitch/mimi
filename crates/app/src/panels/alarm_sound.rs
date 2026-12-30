//! The alarm sounds of mimi-1.2 (alarm-sound.ts, Web Audio there), made here as WAV data in memory: the wail of the
//! ring and the short beeps of the warnings. With MIMI_TEST_MUTE (debug builds only) nothing is played.

use crate::log::note;
use mimi_core::audio::test_mute;
use mimi_core::status::default_speaker;
use slint::{Timer, TimerMode};
use std::cell::RefCell;
use std::f64::consts::TAU;
use std::sync::LazyLock;
use std::time::Duration;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FLAGS, SND_LOOP, SND_MEMORY, SND_NODEFAULT};
use windows::core::PCWSTR;

const RATE: f64 = 44_100.0;

/// A mono 16-bit WAV file of these samples (-1..1).
fn wav(samples: &[f64]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    for v in [16u32, 0x0001_0001, RATE as u32, RATE as u32 * 2, 0x0010_0002] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// One period of the wail (0.55 Hz), so that it loops without a click: a saw and a square near 960 Hz that slide
/// 420 Hz up and down, through a low pass at 2.8 kHz.
fn wail() -> Vec<f64> {
    let (lfo, depth) = (0.55, 420.0);
    let n = (RATE / lfo).round() as usize;
    let secs = n as f64 / RATE;
    // Whole cycles per period.
    let (f1, f2) = ((960.0 * secs).round() / secs, (964.0 * secs).round() / secs);
    let a = 1.0 - (-TAU * 2800.0 / RATE).exp();
    let mut low = 0.0;
    let mut out = vec![0.0; n];
    // Twice: the second pass starts with the filter as the first one left it.
    for _ in 0..2 {
        for (i, o) in out.iter_mut().enumerate() {
            let t = i as f64 / RATE;
            let slide = depth / lfo * (1.0 - (TAU * i as f64 / n as f64).cos()) / TAU;
            let saw = 2.0 * (f1 * t + slide).rem_euclid(1.0) - 1.0;
            let square = if (f2 * t + slide).rem_euclid(1.0) < 0.5 { 1.0 } else { -1.0 };
            low += a * (saw + square - low);
            *o = 0.2 * low;
        }
    }
    out
}

/// `times` short sine beeps, 0.22 s apart.
fn beeps(times: usize, freq: f64) -> Vec<f64> {
    let n = ((times as f64 * 0.22 + 0.2) * RATE) as usize;
    (0..n)
        .map(|i| {
            let t = i as f64 / RATE;
            let one = |k: usize| {
                let t = t - k as f64 * 0.22;
                if !(0.0..0.4).contains(&t) {
                    return 0.0;
                }
                // Up in 20 ms, then down to nothing at 0.35 s.
                let gain = if t < 0.02 { 0.25 * t / 0.02 } else { 0.25 * (0.004f64).powf((t - 0.02) / 0.33) };
                gain * (TAU * freq * t).sin()
            };
            (0..times).map(one).sum()
        })
        .collect()
}

/// False: Windows did not take the sound.
fn play(data: &'static [u8], flags: SND_FLAGS) -> bool {
    // SAFETY: the data lives as long as the process; with SND_MEMORY the pointer is to the WAV bytes.
    let ok = unsafe { PlaySoundW(PCWSTR(data.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT | flags) }.as_bool();
    if !ok {
        note!("sound: Windows did not play it");
    }
    ok
}

/// What the ring knows about its wail.
#[derive(Default)]
struct Siren {
    on: bool,
    playing: bool,
    /// The default speaker the wail went to.
    speaker: Option<String>,
}

impl Siren {
    /// Plays the wail when it does not play: not started, refused before, or the default speaker is another one now.
    fn tick(&mut self, speaker: Option<String>, play: impl FnOnce() -> bool) {
        if self.on && (!self.playing || speaker != self.speaker) {
            self.playing = play();
            self.speaker = speaker;
        }
    }
}

/// How often a ring looks at its sound.
const TICK: Duration = Duration::from_secs(2);

thread_local! {
    static SIREN: RefCell<Siren> = RefCell::default();
    static RING_TICK: Timer = Timer::default();
}

fn sound_wail() {
    static WAIL: LazyLock<Vec<u8>> = LazyLock::new(|| wav(&wail()));
    SIREN.with_borrow_mut(|s| {
        s.tick(default_speaker(), || {
            note!("sound: wail (muted {})", test_mute());
            test_mute() || play(&WAIL, SND_LOOP)
        });
    });
}

/// The wail until `stop`. `also` runs on each ring tick, for what else the ring must try again.
pub fn start_wail(also: fn()) {
    SIREN.set(Siren { on: true, ..Siren::default() });
    sound_wail();
    RING_TICK.with(|t| {
        t.start(TimerMode::Repeated, TICK, move || {
            sound_wail();
            also();
        });
    });
}

pub fn beep(times: usize) {
    static SOON: LazyLock<Vec<u8>> = LazyLock::new(|| wav(&beeps(1, 880.0)));
    static NEAR: LazyLock<Vec<u8>> = LazyLock::new(|| wav(&beeps(2, 1100.0)));
    static MISSED: LazyLock<Vec<u8>> = LazyLock::new(|| wav(&beeps(3, 700.0)));
    note!("sound: beep {times} (muted {})", test_mute());
    if !test_mute() {
        // A beep that fails is not tried again: the card stays on screen.
        play(
            match times {
                1 => &SOON,
                2 => &NEAR,
                _ => &MISSED,
            },
            SND_FLAGS(0),
        );
    }
}

/// Stops whatever this app plays.
pub fn stop() {
    note!("sound: stop");
    SIREN.take();
    RING_TICK.with(Timer::stop);
    // SAFETY: a null name stops the sound.
    let _ = unsafe { PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wail_is_one_loop_of_a_valid_wav() {
        let s = wail();
        assert_eq!(s.len(), (RATE / 0.55).round() as usize);
        let peak = s.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        assert!((0.1..=0.5).contains(&peak), "{peak}");
        let w = wav(&s);
        assert_eq!((&w[..4], &w[8..16], w.len()), (&b"RIFF"[..], &b"WAVEfmt "[..], 44 + 2 * s.len()));
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize, 2 * s.len());
        assert_eq!(u16::from_le_bytes(w[22..24].try_into().unwrap()), 1, "mono");
        assert_eq!(u16::from_le_bytes(w[34..36].try_into().unwrap()), 16, "bits");
    }

    #[test]
    fn a_wail_that_fails_is_tried_again_and_follows_the_default_speaker() {
        let (mut siren, mut calls) = (Siren { on: true, ..Siren::default() }, 0);
        // A player that fails the first time and then works.
        let mut tick = |siren: &mut Siren, speaker: &str| {
            siren.tick(Some(speaker.into()), || {
                calls += 1;
                calls > 1
            });
            calls
        };
        assert_eq!(tick(&mut siren, "speakers"), 1);
        assert!(!siren.playing);
        assert_eq!(tick(&mut siren, "speakers"), 2, "tried again");
        assert_eq!(tick(&mut siren, "speakers"), 2, "plays: not started over");
        assert_eq!(tick(&mut siren, "headphones"), 3, "a new default speaker");
        siren = Siren::default();
        assert_eq!(tick(&mut siren, "headphones"), 3, "stopped");
    }

    #[test]
    fn beeps_are_short_and_soft() {
        let s = beeps(3, 700.0);
        assert!(s.len() < RATE as usize && s.iter().all(|v| v.abs() <= 0.3));
    }
}
