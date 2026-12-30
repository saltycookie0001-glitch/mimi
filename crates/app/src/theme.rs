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

/// The theme of this id; Cocoa (the first) for an unknown one.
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

    #[test]
    fn cocoa_is_first_and_the_default() {
        assert_eq!((index("cocoa"), index("amber"), index("nothing")), (0, 4, 0));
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
