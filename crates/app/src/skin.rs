//! The depth of mimi-1.2 (sheen, inset light and shade, gloss, lamp glow) as images, baked once per size, theme and
//! DPI scale. The software renderer has no inset shadows: a widget lays one of these over its flat colour.

use crate::theme::{THEMES, Theme};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// A raised face (--puff-s and --hl of mimi-1.2), a sunk one (--press), an amber key (--jelly, --jk-s), the lamp.
pub const RAISED: i32 = 0;
pub const SUNK: i32 = 1;
pub const JELLY: i32 = 2;
pub const LAMP: i32 = 3;

/// A panel uses some 20 sizes. A full cache starts again: a chip that changes its width cannot grow it.
const MOST: usize = 96;

thread_local! {
    /// (kind, width, height, radius) in quarter px.
    static CACHE: RefCell<HashMap<[i32; 4], Image>> = RefCell::default();
    /// The colours and the scale of what is in it.
    static MADE_WITH: Cell<(&'static str, f32)> = const { Cell::new(("", 0.0)) };
    static THEME: Cell<usize> = const { Cell::new(0) };
}

/// The row of THEMES that the next faces are made with.
pub fn use_theme(theme: &Theme) {
    THEME.set(crate::theme::index(theme.id));
}

/// The image for a face of this size (logical px), baked on the first use.
pub fn image(kind: i32, w: f32, h: f32, r: f32, scale: f32) -> Image {
    let theme = &THEMES[THEME.get()];
    let key = [kind, (w * 4.0) as i32, (h * 4.0) as i32, (r * 4.0) as i32];
    CACHE.with_borrow_mut(|cache| {
        // The images of other colours or another scale are of no use.
        if MADE_WITH.replace((theme.id, scale)) != (theme.id, scale) {
            cache.clear();
        }
        if let Some(found) = cache.get(&key) {
            return found.clone();
        }
        if cache.len() >= MOST {
            cache.clear();
        }
        let image = bake(kind, w, h, r, scale, theme);
        cache.insert(key, image.clone());
        image
    })
}

/// Straight colour 0xAARRGGBB, its alpha times `k`, over a premultiplied pixel.
pub fn over(below: &mut [f32; 4], argb: u32, k: f32) {
    let [a, r, g, b] = argb.to_be_bytes().map(|v| f32::from(v) / 255.0);
    let a = a * k.clamp(0.0, 1.0);
    for (i, v) in [r, g, b, 1.0].into_iter().enumerate() {
        below[i] = v * a + below[i] * (1.0 - a);
    }
}

/// Distance to the edge of a rounded box with its top left at (0, 0); below 0 inside.
fn edge(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0);
    let qx = (x - w / 2.0).abs() - (w / 2.0 - r);
    let qy = (y - h / 2.0).abs() - (h / 2.0 - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// How far (x, y) is along an ellipse gradient: 1 on the ellipse.
fn radial(x: f32, y: f32, at: (f32, f32), radii: (f32, f32)) -> f32 {
    ((x - at.0) / radii.0).hypot((y - at.1) / radii.1)
}

fn bake(kind: i32, w: f32, h: f32, r: f32, scale: f32, t: &Theme) -> Image {
    let (pw, ph) = ((w * scale).round().max(1.0) as u32, (h * scale).round().max(1.0) as u32);
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(pw, ph);
    for (i, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (((i as u32 % pw) as f32 + 0.5) / scale, ((i as u32 / pw) as f32 + 0.5) / scale);
        // The inset shadow of CSS: what the box moved by dy does not cover, soft over `blur`.
        let inset = |dy: f32, blur: f32| (edge(x, y - dy, w, h, r) / blur.max(1.0 / scale) + 0.5).clamp(0.0, 1.0);
        let mut p = [0.0; 4];
        match kind {
            RAISED => {
                over(&mut p, t.hl, 1.0 - radial(x, y, (0.22 * w, 0.0), (1.1 * w, 0.9 * h)) / 0.62);
                over(&mut p, t.inset_shade, inset(-2.0, 0.0));
                over(&mut p, t.inset_hi, inset(1.5, 0.0));
            }
            SUNK => {
                over(&mut p, t.press_hi, inset(-1.0, 0.0));
                over(&mut p, t.press_shade, inset(2.0, 3.0));
            }
            JELLY => {
                over(&mut p, 0x6BFF_FFFF, 1.0 - radial(x, y, (0.3 * w, 0.15 * h), (0.8 * w, 0.7 * h)) / 0.6);
                over(&mut p, t.jelly_lip & 0x00FF_FFFF | 0x4D00_0000, inset(-2.0, 0.0));
                over(&mut p, 0x80FF_FFFF, inset(1.5, 0.0));
            }
            _ => {
                // The core is 12 of 20 px; around it a soft halo.
                let d = (x - w / 2.0).hypot(y - h / 2.0);
                let am = t.am & 0x00FF_FFFF;
                over(&mut p, am | 0x6B00_0000, 1.0 - d / (w / 2.0));
                let core = 0.3 * w;
                over(&mut p, am | 0x4D00_0000, ((core - d) / (core * 0.5)).clamp(0.0, 1.0));
                over(&mut p, am | 0xFF00_0000, (core * 0.5 - d) * scale + 0.5);
                over(&mut p, t.am_hi, 1.0 - d / (core * 0.36));
            }
        }
        // The lamp is round by itself.
        let cover = if kind == LAMP { 1.0 } else { (0.5 - edge(x, y, w, h, r) * scale).clamp(0.0, 1.0) };
        let [red, g, b, a] = p.map(|v| (v * cover * 255.0).round() as u8);
        *pixel = Rgba8Pixel::new(red, g, b, a);
    }
    Image::from_rgba8_premultiplied(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_raised_face_is_light_on_top_dark_at_the_bottom_and_clear_outside() {
        let image = bake(RAISED, 40.0, 24.0, 12.0, 1.5, &THEMES[0]);
        assert_eq!((image.size().width, image.size().height), (60, 36));
        let buffer = image.to_rgba8_premultiplied().unwrap();
        let at = |x: usize, y: usize| buffer.as_slice()[y * 60 + x];
        assert_eq!(at(0, 0).a, 0, "outside the corner");
        assert!(at(30, 0).r > at(30, 18).r && at(30, 0).a > 0);
        assert!(at(30, 35).a > at(30, 18).a && at(30, 35).r < 20);
        assert!(buffer.as_slice().iter().all(|p| p.r <= p.a && p.g <= p.a && p.b <= p.a), "premultiplied");
    }

    #[test]
    fn a_full_cache_and_new_colours_start_again() {
        for i in 0..=MOST {
            image(SUNK, 24.0 + i as f32, 24.0, 12.0, 1.0);
        }
        assert_eq!(CACHE.with_borrow(HashMap::len), 1);
        use_theme(&THEMES[1]);
        image(SUNK, 90.0, 24.0, 12.0, 1.0);
        image(SUNK, 91.0, 24.0, 12.0, 1.0);
        assert_eq!(CACHE.with_borrow(HashMap::len), 2);
    }
}
