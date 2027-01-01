//! The five level bars of the music strip: their heights from the speaker's one peak value.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Heights in half logical px: whole numbers, so that an unchanged picture is not drawn again.
pub type Heights = [u8; 5];

/// Bars that do not move (reduced motion): 9, 16, 12, 18, 7 px.
pub const STILL: Heights = [18, 32, 24, 36, 14];

/// The height in silence and the highest one, px.
const LOW: f32 = 3.0;
const HIGH: f32 = 18.0;
/// Each bar: its weight, and how many steps old the level is that it shows.
const SHAPE: [(f32, usize); 5] = [(0.6, 2), (0.9, 0), (0.75, 1), (1.0, 0), (0.55, 3)];
/// A bar rises at once and falls at most this far in one step, px.
const FALL: f32 = 2.5;

/// The speaker's last peak, as f32 bits. The volume thread writes it (at most 30 a second) and wakes nothing.
static PEAK: AtomicU32 = AtomicU32::new(0);

pub fn hear(peak: f32) {
    PEAK.store(peak.to_bits(), Relaxed);
}

pub fn heard() -> f32 {
    f32::from_bits(PEAK.load(Relaxed))
}

/// The bars move only while the music strip (it shows while a song plays) can be seen and may move.
pub fn wanted(music: bool, panel: bool, tucked: bool, full_screen: bool, ring: bool, calm: bool) -> bool {
    music && !(panel || tucked || full_screen || ring || calm)
}

#[derive(Default)]
pub struct Bars {
    /// The last levels, the newest first.
    levels: [f32; 4],
    px: [f32; 5],
}

impl Bars {
    /// One step on with this peak (0..1).
    pub fn step(&mut self, peak: f32) -> Heights {
        self.levels.rotate_right(1);
        // The root: quiet music still moves them.
        self.levels[0] = peak.clamp(0.0, 1.0).sqrt();
        std::array::from_fn(|i| {
            let (weight, age) = SHAPE[i];
            self.px[i] = (LOW + (HIGH - LOW) * weight * self.levels[age]).max(self.px[i] - FALL);
            (self.px[i] * 2.0).round() as u8
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_follow_a_level_sequence_and_settle_low_in_silence() {
        let mut bars = Bars::default();
        // A loud step: the bars of the newest level rise at once, the older ones wait.
        assert_eq!(bars.step(1.0), [6, 33, 6, 36, 6]);
        assert_eq!(bars.step(1.0), [6, 33, 29, 36, 6]);
        assert_eq!(bars.step(1.0), [24, 33, 29, 36, 6]);
        assert_eq!(bars.step(1.0), [24, 33, 29, 36, 23]);
        // Silence: 2.5 px down a step, until the low height.
        assert_eq!(bars.step(0.0), [24, 28, 29, 31, 23]);
        let settled = (0..20).map(|_| bars.step(0.0)).last().unwrap();
        assert_eq!(settled, [6; 5]);
        assert!(bars.step(7.0).iter().all(|&h| h <= 36));
    }

    #[test]
    fn the_bars_stop_in_each_stop_case() {
        assert!(wanted(true, false, false, false, false, false));
        // Paused (no music strip), a panel, tucked, full screen, a ring, reduced motion.
        for i in 0..6 {
            let on = |n| i == n;
            assert!(!wanted(!on(0), on(1), on(2), on(3), on(4), on(5)), "case {i}");
        }
    }

    #[test]
    fn the_peak_goes_through() {
        hear(0.42);
        assert_eq!(heard(), 0.42);
    }
}
