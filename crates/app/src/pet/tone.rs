//! The colour that Mimi takes from outside (a song's cover, the wallpaper): the leading colour of a picture, its two
//! tones for Night and White, and the fade between two colours. Nothing here touches the system.

use super::tint::Tint;

/// How long one colour takes to turn into the next one.
const FADE_SECS: f64 = 0.3;
/// Channel values of 0..255: below, above and between them a pixel has no colour of its own.
const NEAR_BLACK: u8 = 40;
const NEAR_WHITE: u8 = 220;
const GREY: u8 = 32;
const HUES: usize = 24;

fn rgb(colour: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| f32::from((colour >> s) as u8) / 255.0)
}

fn argb(c: [f32; 3]) -> u32 {
    c.iter().fold(0xFF, |out, v| (out << 8) | (v * 255.0).round() as u32)
}

/// (hue in turns, HSL saturation).
fn hue_sat(colour: u32) -> (f32, f32) {
    let [r, g, b] = rgb(colour);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let d = high - low;
    if d <= 0.0 {
        return (0.0, 0.0);
    }
    let sixth = if high == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if high == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (sixth / 6.0, d / (1.0 - (high + low - 1.0).abs()))
}

fn hsl(h: f32, s: f32, l: f32) -> [f32; 3] {
    let a = s * l.min(1.0 - l);
    [0.0, 8.0, 4.0].map(|n: f32| {
        let k = (n + h * 12.0) % 12.0;
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

/// The colour of this hue and saturation that is as light as `y` (APCA's luminance), whatever the hue.
fn at_luminance(h: f32, s: f32, y: f32) -> u32 {
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..20 {
        let mid = (low + high) / 2.0;
        let [r, g, b] = hsl(h, s, mid).map(|v| v.powf(2.4));
        if 0.2126 * r + 0.7152 * g + 0.0722 * b < y { low = mid } else { high = mid }
    }
    argb(hsl(h, s, (low + high) / 2.0))
}

/// The leading colour of straight-alpha RGBA pixels: the strongest hue, each pixel weighed by how colourful it is.
/// None: only black, white and grey.
pub fn leading(pixels: &[u8]) -> Option<u32> {
    let mut hues = [[0.0f32; 4]; HUES];
    for &[r, g, b, a] in pixels.as_chunks::<4>().0 {
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        if a < 128 || high < NEAR_BLACK || low > NEAR_WHITE || high - low < GREY {
            continue;
        }
        let colour = argb([r, g, b].map(|v| f32::from(v) / 255.0));
        let weight = f32::from(high - low);
        let sum = &mut hues[(hue_sat(colour).0 * HUES as f32) as usize % HUES];
        for (sum, v) in sum.iter_mut().zip([f32::from(r), f32::from(g), f32::from(b), 1.0]) {
            *sum += v * weight;
        }
    }
    // With its two neighbours: one hue must not lose because it lies on a border.
    let near = |i: usize| [HUES - 1, 0, 1].map(|d| hues[(i + d) % HUES]);
    let weight = |i: usize| near(i).iter().map(|s| s[3]).sum::<f32>();
    let best = (0..HUES).max_by(|&a, &b| weight(a).total_cmp(&weight(b)))?;
    let total = weight(best);
    (total > 0.0).then(|| argb([0, 1, 2].map(|c| near(best).iter().map(|s| s[c]).sum::<f32>() / total / 255.0)))
}

/// The wash on the body: deep on Night, pale on White.
pub fn body(colour: u32, light: bool) -> u32 {
    let (h, s) = hue_sat(colour);
    if light { at_luminance(h, s.clamp(0.3, 0.83), 0.76) } else { at_luminance(h, s.clamp(0.3, 0.48), 0.036) }
}

/// The level bars: light and clear on Night, dark on White.
pub fn bars(colour: u32, light: bool) -> u32 {
    let (h, s) = hue_sat(colour);
    if light { at_luminance(h, s.clamp(0.45, 0.65), 0.11) } else { at_luminance(h, s.clamp(0.5, 1.0), 0.55) }
}

/// The song's colour, else the wallpaper's; None: the theme's.
pub fn source(song: Option<u32>, wallpaper: Option<u32>) -> Option<u32> {
    song.or(wallpaper)
}

/// The way from one leading colour to the next. None: the theme's own.
#[derive(Default)]
pub struct Fade {
    from: Option<u32>,
    to: Option<u32>,
    start: Option<f64>,
}

impl Fade {
    fn mix(&self, now: f64) -> f32 {
        self.start.map_or(1.0, |at| ((now - at) / FADE_SECS).clamp(0.0, 1.0) as f32)
    }

    /// A new goal. `at_once`: reduced motion, or nobody can see it.
    pub fn aim(&mut self, to: Option<u32>, now: f64, at_once: bool) {
        if at_once {
            (self.from, self.to, self.start) = (to, to, None);
        } else if to != self.to {
            let nearer = if self.mix(now) < 0.5 { self.from } else { self.to };
            (self.from, self.to, self.start) = (nearer, to, (nearer != to).then_some(now));
        }
    }

    /// The clock must run.
    pub fn busy(&self, now: f64) -> bool {
        self.mix(now) < 1.0
    }

    /// The colours of this moment. `light`: None for a colour theme, which keeps its own; `own`: its bars.
    pub fn tint(&self, now: f64, light: Option<bool>, own: u32) -> Tint {
        let Some(light) = light else { return Tint::default() };
        let mix = self.mix(now);
        let from = if mix < 1.0 { self.from } else { self.to };
        let bar = |c: Option<u32>| c.map(|c| bars(c, light));
        let bars = (bar(from).is_some() || bar(self.to).is_some()).then(|| {
            let (a, b) = (rgb(bar(from).unwrap_or(own)), rgb(bar(self.to).unwrap_or(own)));
            argb([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * mix))
        });
        let wash = |c: Option<u32>| c.map(|c| body(c, light));
        Tint { from: wash(from), to: wash(self.to), mix: if mix < 1.0 { mix } else { 0.0 }, off: false, bars }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(colours: &[([u8; 3], usize)]) -> Vec<u8> {
        colours.iter().flat_map(|&([r, g, b], n)| [r, g, b, 255].repeat(n)).collect()
    }

    #[test]
    fn the_leading_colour_of_a_picture() {
        assert_eq!(leading(&picture(&[([200, 40, 40], 9)])), Some(0xFFC8_2828));
        assert_eq!(leading(&picture(&[([128, 128, 128], 9)])), None);
        assert_eq!(leading(&picture(&[([10, 0, 0], 9), ([255, 240, 240], 9)])), None);
        // Much grey and black, some blue, less orange.
        let mixed = picture(&[([90, 90, 90], 50), ([0, 0, 0], 50), ([30, 60, 210], 12), ([230, 130, 20], 5)]);
        assert_eq!(leading(&mixed), Some(0xFF1E_3CD2));
        assert_eq!(leading(&[]), None);
    }

    #[test]
    fn the_song_goes_before_the_wallpaper_and_that_before_the_theme() {
        assert_eq!((source(Some(1), Some(2)), source(None, Some(2)), source(None, None)), (Some(1), Some(2), None));
    }

    #[test]
    fn a_fade_ends_and_its_clock_stops() {
        let (red, blue) = (Some(0xFFC8_2828), Some(0xFF1E_3CD2));
        let mut fade = Fade::default();
        fade.aim(red, 1.0, false);
        assert!(fade.busy(1.0) && fade.busy(1.29) && !fade.busy(1.31));
        let half = fade.tint(1.15, Some(false), 0);
        assert!(half.from.is_none() && half.to.is_some() && (half.mix - 0.5).abs() < 0.01);
        let done = fade.tint(1.31, Some(false), 0);
        assert!(done.from == done.to && done.mix == 0.0 && done.to == red.map(|c| body(c, false)));
        // Past half way to blue, a new goal starts from blue.
        fade.aim(blue, 2.0, false);
        fade.aim(None, 2.2, false);
        assert_eq!((fade.from, fade.to), (blue, None));
        // Before half way it starts from where it came.
        fade.aim(red, 3.0, false);
        fade.aim(blue, 3.1, false);
        assert_eq!((fade.from, fade.to), (None, blue));
    }

    #[test]
    fn reduced_motion_changes_at_once() {
        let mut fade = Fade::default();
        fade.aim(Some(0xFFC8_2828), 1.0, false);
        fade.aim(Some(0xFFC8_2828), 1.1, true);
        assert!(!fade.busy(1.1));
        fade.aim(Some(0xFF1E_3CD2), 1.2, true);
        assert!(!fade.busy(1.2) && fade.tint(1.2, Some(true), 0).from == Some(body(0xFF1E_3CD2, true)));
    }

    #[test]
    fn a_colour_theme_keeps_its_own() {
        let mut fade = Fade::default();
        fade.aim(source(Some(0xFFC8_2828), Some(0xFF1E_3CD2)), 1.0, false);
        assert_eq!(fade.tint(1.1, None, 5), Tint::default());
        assert_eq!(fade.tint(9.0, None, 5), Tint::default());
    }
}
