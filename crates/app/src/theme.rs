//! The colours: the chosen theme (themes.rs) for the pet (Direct2D) and for the panels (the Slint global `K`, filled
//! from here), and the colours that no theme changes. Colours are 0xAARRGGBB.

use crate::K;
use slint::Color;

pub use crate::themes::{THEMES, Theme};

/// Alarm red: the same in every theme. It goes on `alarm_back`.
pub const ALARM_RED: u32 = 0xFFFF4B2E;
/// The Spotify logo keeps its brand colours.
const SPOTIFY: u32 = 0xFF1ED760;
const SPOTIFY_INK: u32 = 0xFF191414;

/// The theme of this id; the default (the first) for no choice or an unknown one.
pub fn index(id: &str) -> usize {
    THEMES.iter().position(|t| t.id == id).unwrap_or(0)
}

pub fn color(argb: u32) -> Color {
    Color::from_argb_encoded(argb)
}

impl Theme {
    /// Puts the theme into the panels' global.
    pub fn fill(&self, k: &K) {
        k.set_light(self.light);
        k.set_ink(color(self.ink));
        k.set_clay(color(self.clay));
        k.set_raised(color(self.raised));
        k.set_groove(color(self.groove));
        k.set_txt(color(self.txt));
        k.set_dim(color(self.dim));
        k.set_am(color(self.am));
        k.set_win(color(self.win));
        k.set_led(color(self.led));
        k.set_lip(color(self.lip));
        k.set_jelly_hi(color(self.jelly_hi));
        k.set_jelly_lo(color(self.jelly_lo));
        k.set_jelly_lip(color(self.jelly_lip));
        k.set_sel_hi(color(self.sel_hi));
        k.set_am_hi(color(self.am_hi));
        k.set_clay_hi(color(self.clay_hi));
        k.set_tile_hi(color(self.tile_hi));
        k.set_tile_hover(color(self.tile_hover));
        k.set_tile_press(color(self.tile_press));
        k.set_slot_press(color(self.slot_press));
        k.set_hover(color(self.hover));
        k.set_switch_off(color(self.switch_off));
        k.set_knob_off(color(self.knob_off));
        k.set_knob_on(color(self.knob_on));
        k.set_vknob(color(self.vknob));
        k.set_sw_ring(color(self.sw_ring));
        k.set_on_accent(color(self.on_accent));
        k.set_fill(color(self.fill));
        k.set_fill_hi(color(self.fill_hi));
        k.set_hair(color(self.hair));
        k.set_hair_soft(color(self.hair_soft));
        k.set_slot_dash(color(self.slot_dash));
        k.set_bad(color(self.bad));
        k.set_red(color(ALARM_RED));
        k.set_alarm_back(color(self.alarm_back));
        k.set_spotify(color(SPOTIFY));
        k.set_spotify_ink(color(SPOTIFY_INK));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance of an opaque colour.
    fn luminance(argb: u32) -> f64 {
        let channel = |shift: u32| {
            let c = f64::from((argb >> shift) & 0xFF) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn the_alarm_red_reads_on_its_panel_in_every_theme() {
        for t in &THEMES {
            assert!(t.alarm_back >> 24 == 0xFF && contrast(ALARM_RED, t.alarm_back) >= 3.0, "{}", t.id);
        }
    }

    #[test]
    fn text_reads_on_every_theme() {
        for t in &THEMES {
            for (what, text, under) in [("txt", t.txt, t.ink), ("txt on clay", t.txt, t.clay), ("dim", t.dim, t.clay), ("on accent", t.on_accent, t.jelly_lo)] {
                assert!(contrast(text, under) >= 4.5, "{} {what} {:.2}", t.id, contrast(text, under));
            }
        }
    }

    /// The words of a strip lie on the body (ink), its countdown on a chip and its time in the LED window.
    #[test]
    fn the_strip_reads_on_every_theme() {
        for t in &THEMES {
            for (what, text, under, least) in
                [("label", t.txt, t.ink, 4.5), ("of", t.dim, t.ink, 4.5), ("clock", t.am, t.ink, 3.0), ("chip", t.am, t.clay, 3.0), ("led", t.led, t.win, 3.0), ("bar", t.am, t.groove, 2.0)]
            {
                assert!(contrast(text, under) >= least, "{} {what} {:.2}", t.id, contrast(text, under));
            }
        }
    }

    /// The name of the selected section lies on its pill, and the pill on the body: its band at the top, ink below.
    #[test]
    fn the_name_on_the_pill_reads_on_every_theme() {
        for t in &THEMES {
            for under in [t.ink, t.band] {
                let on = flat(t.pill, under);
                let (ratio, lc) = (contrast(t.txt, on), apca(t.txt, on));
                assert!(ratio >= 4.5 && lc >= 75.0, "{} on {on:08X}: {ratio:.2} Lc {lc:.1}", t.id);
            }
        }
    }

    /// The wash is strongest at its left edge, where it is the colour itself; the sheen and the pill may lie on it.
    #[test]
    fn text_reads_on_the_strongest_tint_of_every_theme() {
        for t in &THEMES {
            let lit = flat(t.sheen, t.tint);
            let picked = flat(t.pill, lit);
            for (what, text, under, least) in [("txt", t.txt, t.tint, 75.0), ("dim", t.dim, t.tint, 60.0), ("lit txt", t.txt, lit, 75.0), ("lit dim", t.dim, lit, 60.0), ("pill", t.txt, picked, 75.0)]
            {
                let (ratio, lc) = (contrast(text, under), apca(text, under));
                assert!(ratio >= 4.5 && lc >= least, "{} {what} on {under:08X}: {ratio:.2} Lc {lc:.1}", t.id);
            }
        }
    }

    /// The same rule for the colours that come from outside, whatever their hue.
    #[test]
    fn text_reads_on_the_colour_of_any_picture_on_night_and_white() {
        for (t, light) in [(&THEMES[0], false), (&THEMES[7], true)] {
            assert_eq!(t.id, if light { "white" } else { "night" });
            for hue in 0..360u32 {
                // Full saturation: one channel full, one empty, one on the way.
                let (part, x) = (hue / 60, (hue % 60) * 255 / 60);
                let [r, g, b] = [[255, x, 0], [255 - x, 255, 0], [0, 255, x], [0, 255 - x, 255], [x, 0, 255], [255, 0, 255 - x]][part as usize];
                let colour = 0xFF00_0000 | r << 16 | g << 8 | b;
                let tint = crate::pet::tone::body(colour, light);
                let lit = flat(t.sheen, tint);
                let picked = flat(t.pill, lit);
                for (what, text, under, least) in [("txt", t.txt, tint, 75.0), ("dim", t.dim, tint, 60.0), ("lit txt", t.txt, lit, 75.0), ("lit dim", t.dim, lit, 60.0), ("pill", t.txt, picked, 75.0)]
                {
                    let (ratio, lc) = (contrast(text, under), apca(text, under));
                    assert!(ratio >= 4.5 && lc >= least, "{} hue {hue} {what} on {under:08X}: {ratio:.2} Lc {lc:.1}", t.id);
                }
                let bars = crate::pet::tone::bars(colour, light);
                assert!(contrast(bars, t.ink) >= 3.0 && contrast(bars, tint) >= 3.0, "{} hue {hue} bars {bars:08X}", t.id);
            }
        }
    }

    #[test]
    fn night_is_first_and_the_default() {
        assert_eq!((index("night"), index(""), index("nothing"), index("cocoa")), (0, 0, 0, 1));
        assert_eq!(THEMES[0].id, "night");
    }

    /// APCA 0.0.98G: the lightness contrast (Lc) of text on an opaque background, as a positive number.
    fn apca(text: u32, under: u32) -> f64 {
        let y = |argb: u32| {
            let channel = |shift: u32| (f64::from((argb >> shift) & 0xFF) / 255.0).powf(2.4);
            let y = 0.212_672_9 * channel(16) + 0.715_152_2 * channel(8) + 0.072_175 * channel(0);
            if y < 0.022 { y + (0.022 - y).powf(1.414) } else { y }
        };
        let (text, under) = (y(text), y(under));
        let raw = if under > text { (under.powf(0.56) - text.powf(0.57)) * 1.14 } else { (under.powf(0.65) - text.powf(0.62)) * 1.14 };
        if raw.abs() < 0.1 { 0.0 } else { (raw.abs() - 0.027) * 100.0 }
    }

    /// A see-through colour over an opaque one.
    fn flat(over: u32, under: u32) -> u32 {
        let a = over >> 24;
        [16, 8, 0].iter().fold(0xFF00_0000, |out, s| out | ((((over >> s) & 0xFF) * a + ((under >> s) & 0xFF) * (255 - a)) / 255) << s)
    }

    #[test]
    fn the_default_theme_passes_wcag_and_apca() {
        // The reference values of APCA: black on white and white on black.
        assert!((apca(0xFF00_0000, 0xFFFF_FFFF) - 106.0).abs() < 0.1 && (apca(0xFFFF_FFFF, 0xFF00_0000) - 107.9).abs() < 0.1);
        let t = &THEMES[0];
        let fields = [flat(t.fill, t.clay), flat(t.fill_hi, t.clay)];
        let backs = [t.ink, t.clay, t.raised, t.groove, t.tile_hi, t.tile_hover, t.tile_press, t.hover, fields[0], fields[1]];
        // (text, its backgrounds, least APCA Lc). Every pair also needs the WCAG 4.5:1 of small text.
        let pairs: [(&str, u32, &[u32], f64); 11] = [
            ("txt", t.txt, &backs, 75.0),
            ("on accent", t.on_accent, &[t.jelly_hi, t.jelly_lo, t.sel_hi], 75.0),
            ("dim", t.dim, &backs, 60.0),
            ("am", t.am, &backs, 60.0),
            ("bad", t.bad, &[t.ink, t.clay, t.raised, t.groove], 60.0),
            ("jelly_hi", t.jelly_hi, &[t.on_accent], 75.0),
            ("led", t.led, &[t.win], 75.0),
            ("ink on txt", t.ink, &[t.txt], 75.0),
            ("ink on am", t.ink, &[t.am], 60.0),
            ("ink on bad", t.ink, &[t.bad], 60.0),
            ("clay on bad", t.clay, &[t.bad], 60.0),
        ];
        for (what, text, unders, least) in pairs {
            for &under in unders {
                let (ratio, lc) = (contrast(text, under), apca(text, under));
                assert!(ratio >= 4.5 && lc >= least, "{what} on {under:08X}: {ratio:.2} Lc {lc:.1}");
            }
        }
    }

    /// Hex colours of a Slint file that are not black shading.
    fn strays(source: &str) -> Vec<String> {
        source
            .split('#')
            .skip(1)
            .map(|s| s.chars().take_while(char::is_ascii_hexdigit).collect::<String>().to_ascii_lowercase())
            .filter(|h| matches!(h.len(), 3 | 4 | 6 | 8) && !h.starts_with("000000"))
            .collect()
    }

    /// Every .slint file below `dir`: a new panel is checked without a change here.
    fn slint_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                slint_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "slint") {
                out.push(path);
            }
        }
    }

    #[test]
    fn no_colour_is_written_outside_the_theme() {
        let mut ui = Vec::new();
        slint_files(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui"), &mut ui);
        assert!(ui.len() > 10, "{ui:?}");
        for path in ui {
            assert_eq!(strays(&std::fs::read_to_string(&path).unwrap()), Vec::<String>::new(), "{path:?}");
        }
        // The pet: six-digit literals in the brushes are black or white only.
        let brushes = include_str!("pet/shapes/brushes.rs");
        let strays_rs: Vec<&str> = brushes.split("0x").skip(1).filter_map(|s| s.get(..6)).filter(|h| h.chars().all(|c| c.is_ascii_hexdigit()) && !matches!(*h, "000000" | "FFFFFF")).collect();
        assert_eq!(strays_rs, Vec::<&str>::new());
    }
}
