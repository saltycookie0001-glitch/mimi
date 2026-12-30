//! The glaze bowl of the update panel (mimi-1.2: the porthole with Mimi's paws on the rim), baked as one image in the
//! theme's colours. The software renderer has no round clip: the glaze is drawn here, and only when its level changes.

use crate::skin::over;
use crate::theme::{THEMES, Theme};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::RefCell;

/// The side of the image, logical px (update.slint).
pub const SIDE: f32 = 160.0;
const MID: f32 = SIDE / 2.0;
const OUTER: f32 = 74.0;
const INNER: f32 = 63.0;

/// Where the glaze stands for a level of 0 to 100, logical px from the top of the image. 100 covers the whole bowl.
pub fn surface(level: i64) -> f32 {
    let (top, bottom) = (MID - INNER - 8.0, MID + INNER - 6.0);
    bottom - level.clamp(0, 100) as f32 / 100.0 * (bottom - top)
}

/// What an image was made for: theme, level, red, the bits of the scale.
type Key = (usize, i64, bool, u32);

thread_local!(static LAST: RefCell<Option<(Key, Image)>> = const { RefCell::new(None) });

/// The last image is kept: a panel is filled often and the glaze moves rarely.
pub fn image(theme: usize, level: i64, red: bool, scale: f32) -> Image {
    let key = (theme, level, red, scale.to_bits());
    LAST.with_borrow_mut(|last| match last {
        Some((k, image)) if *k == key => image.clone(),
        _ => {
            let image = bake(level, red, scale, &THEMES[theme.min(THEMES.len() - 1)]);
            *last = Some((key, image.clone()));
            image
        }
    })
}

/// Cover of a pixel by a disc: 1 inside, 0 outside, one pixel of blend between.
fn disc(x: f32, y: f32, at: (f32, f32), r: f32, scale: f32) -> f32 {
    (0.5 + (r - (x - at.0).hypot(y - at.1)) * scale).clamp(0.0, 1.0)
}

/// The same for an ellipse turned by `angle` radians.
fn oval(x: f32, y: f32, at: (f32, f32), radii: (f32, f32), angle: f32, scale: f32) -> f32 {
    let (sin, cos) = angle.sin_cos();
    let (dx, dy) = (x - at.0, y - at.1);
    let (u, v) = (dx * cos + dy * sin, dy * cos - dx * sin);
    let d = (u / radii.0).hypot(v / radii.1);
    (0.5 + (1.0 - d) * radii.1.min(radii.0) * scale).clamp(0.0, 1.0)
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let (a, b) = (a.to_be_bytes(), b.to_be_bytes());
    let t = t.clamp(0.0, 1.0);
    u32::from_be_bytes(std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8))
}

fn bake(level: i64, red: bool, scale: f32, t: &Theme) -> Image {
    let side = (SIDE * scale).round().max(1.0) as u32;
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(side, side);
    let (top, bottom) = if red { (mix(t.bad, 0xFFFF_FFFF, 0.22), t.bad) } else { (t.jelly_hi, t.jelly_lo) };
    let line = if red { 0x99FF_FFFF } else { t.am_hi };
    let still = surface(level);
    for (i, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (((i as u32 % side) as f32 + 0.5) / scale, ((i as u32 / side) as f32 + 0.5) / scale);
        let mut p = [0.0; 4];
        let at = (MID, MID);
        // The lip under the bowl, then the rim: lighter above, darker below.
        over(&mut p, t.lip, disc(x, y, (MID, MID + 4.0), OUTER, scale));
        let rim = disc(x, y, at, OUTER, scale);
        let down = (y - (MID - OUTER)) / (2.0 * OUTER);
        over(&mut p, mix(t.raised, t.clay, down), rim);
        over(&mut p, t.inset_hi, rim * (1.0 - disc(x, y, (MID, MID + 2.0), OUTER, scale)));
        over(&mut p, t.inset_shade, rim * (1.0 - disc(x, y, (MID, MID - 2.5), OUTER, scale)));
        // The hollow, with a shade under its upper edge.
        let inside = disc(x, y, at, INNER, scale);
        over(&mut p, t.lip, disc(x, y, at, INNER + 2.5, scale) * (1.0 - inside));
        over(&mut p, t.groove, inside);
        over(&mut p, t.press_shade, inside * (1.0 - ((INNER + 5.0 - (x - MID).hypot(y - MID - 7.0)) / 10.0).clamp(0.0, 1.0)));
        // The glaze: a paler wave behind, the body, a light line on top.
        let back = still - 5.0 + 3.5 * (x / 14.0 + 2.6).sin();
        over(&mut p, bottom & 0x00FF_FFFF | 0x7300_0000, inside * ((y - back) * scale + 0.5).clamp(0.0, 1.0));
        let front = still + 3.5 * (x / 17.0 + 0.4).sin();
        let body = inside * ((y - front) * scale + 0.5).clamp(0.0, 1.0);
        over(&mut p, mix(top, bottom, (y - front) / (MID + INNER - front).max(1.0)), body);
        over(&mut p, line, body * ((front + 2.2 - y) * scale + 0.5).clamp(0.0, 1.0));
        over(&mut p, 0x66FF_FFFF, body * oval(x, y, (MID - 34.0, front + 15.0), (13.0, 4.5), -0.5, scale));
        over(&mut p, 0x40FF_FFFF, body * disc(x, y, (MID - 45.0, front + 28.0), 2.6, scale));
        // Mimi's paws hold the rim, one at each side of her face.
        for side_of in [-1.0f32, 1.0] {
            let paw = (MID + side_of * 56.0, MID - 49.0);
            let turn = side_of * 0.72;
            over(&mut p, t.lip, oval(x, y, (paw.0, paw.1 + 2.5), (14.5, 10.5), turn, scale));
            // The edge of the face, so that a pale paw shows on a pale rim.
            over(&mut p, t.face_ring, oval(x, y, paw, (15.8, 11.8), turn, scale));
            let cover = oval(x, y, paw, (14.5, 10.5), turn, scale);
            over(&mut p, mix(t.face, t.face_lo, (y - paw.1 + 9.0) / 18.0), cover);
            over(&mut p, t.face_edge, cover * (1.0 - oval(x, y, (paw.0, paw.1 - 2.0), (14.5, 10.5), turn, scale)));
            // Two folds between the toes, towards the middle of the bowl.
            for toe in [-3.6f32, 3.6] {
                let (sin, cos) = turn.sin_cos();
                let fold = (paw.0 + toe * cos - 5.0 * sin, paw.1 + toe * sin + 5.0 * cos);
                over(&mut p, t.face_edge, cover * oval(x, y, fold, (1.0, 4.0), turn, scale));
            }
        }
        let [r, g, b, a] = p.map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8);
        *pixel = Rgba8Pixel::new(r, g, b, a);
    }
    Image::from_rgba8_premultiplied(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glaze_rises_with_the_level_and_the_corners_stay_clear() {
        let at = |level: i64, x: usize, y: usize| {
            let image = bake(level, false, 1.0, &THEMES[0]);
            let buffer = image.to_rgba8_premultiplied().unwrap();
            let p = buffer.as_slice()[y * SIDE as usize + x];
            (p.r, p.g, p.b, p.a)
        };
        assert_eq!(at(50, 0, 0).3, 0);
        let empty = at(0, 80, 80);
        assert_eq!(at(20, 80, 80), empty, "the middle is still empty");
        assert!(at(80, 80, 80).0 > empty.0.saturating_add(80), "amber reaches the middle");
        assert!(surface(0) > surface(50) && surface(100) < MID - INNER);
    }

    #[test]
    fn every_theme_bakes_premultiplied_at_every_level() {
        for t in &THEMES {
            for red in [false, true] {
                let image = bake(68, red, 1.5, t);
                assert_eq!(image.size().width, 240);
                assert!(image.to_rgba8_premultiplied().unwrap().as_slice().iter().all(|p| p.r <= p.a && p.g <= p.a && p.b <= p.a), "{}", t.id);
            }
        }
    }
}
