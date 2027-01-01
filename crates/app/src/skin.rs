//! The glow of a lamp as an image, baked once per size, theme and DPI scale: the software renderer has no gradient
//! of its kind.

use crate::theme::{THEMES, Theme};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// A full cache starts again.
const MOST: usize = 96;

thread_local! {
    /// (width, height) in quarter px.
    static CACHE: RefCell<HashMap<[i32; 2], Image>> = RefCell::default();
    /// The colours and the scale of what is in it.
    static MADE_WITH: Cell<(&'static str, f32)> = const { Cell::new(("", 0.0)) };
    static THEME: Cell<usize> = const { Cell::new(0) };
}

/// The row of THEMES that the next lamps are made with.
pub fn use_theme(theme: &Theme) {
    THEME.set(crate::theme::index(theme.id));
}

/// The image for a lamp of this size (logical px), baked on the first use.
pub fn image(w: f32, h: f32, scale: f32) -> Image {
    let theme = &THEMES[THEME.get()];
    let key = [(w * 4.0) as i32, (h * 4.0) as i32];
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
        let image = bake(w, h, scale, theme);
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

fn bake(w: f32, h: f32, scale: f32, t: &Theme) -> Image {
    let (pw, ph) = ((w * scale).round().max(1.0) as u32, (h * scale).round().max(1.0) as u32);
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(pw, ph);
    for (i, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (((i as u32 % pw) as f32 + 0.5) / scale, ((i as u32 / pw) as f32 + 0.5) / scale);
        let mut p = [0.0; 4];
        // The core is 12 of 20 px; around it a soft halo.
        let d = (x - w / 2.0).hypot(y - h / 2.0);
        let am = t.am & 0x00FF_FFFF;
        over(&mut p, am | 0x6B00_0000, 1.0 - d / (w / 2.0));
        let core = 0.3 * w;
        over(&mut p, am | 0x4D00_0000, ((core - d) / (core * 0.5)).clamp(0.0, 1.0));
        over(&mut p, am | 0xFF00_0000, (core * 0.5 - d) * scale + 0.5);
        over(&mut p, t.am_hi, 1.0 - d / (core * 0.36));
        let [red, g, b, a] = p.map(|v| (v * 255.0).round() as u8);
        *pixel = Rgba8Pixel::new(red, g, b, a);
    }
    Image::from_rgba8_premultiplied(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lamp_glows_in_the_middle_and_is_clear_at_the_corner() {
        let image = bake(20.0, 20.0, 1.5, &THEMES[0]);
        assert_eq!((image.size().width, image.size().height), (30, 30));
        let buffer = image.to_rgba8_premultiplied().unwrap();
        let at = |x: usize, y: usize| buffer.as_slice()[y * 30 + x];
        assert_eq!((at(0, 0).a, at(15, 15).a), (0, 255));
        assert!(buffer.as_slice().iter().all(|p| p.r <= p.a && p.g <= p.a && p.b <= p.a), "premultiplied");
    }

    #[test]
    fn a_full_cache_and_new_colours_start_again() {
        for i in 0..=MOST {
            image(24.0 + i as f32, 24.0, 1.0);
        }
        assert_eq!(CACHE.with_borrow(HashMap::len), 1);
        use_theme(&THEMES[1]);
        image(90.0, 24.0, 1.0);
        image(91.0, 24.0, 1.0);
        assert_eq!(CACHE.with_borrow(HashMap::len), 2);
    }
}
