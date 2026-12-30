//! The pictures of the Kiln: the clay art of mimi-1.2 (kiln-art.ts, grow-art.ts, kiln.css), drawn once into PNG
//! masters (ui/panels/kiln-art) and resized here to the pixels of the screen; and the Mimi that wears the pieces.

use super::rules::Eyes;
use crate::theme::Theme;
use image::imageops::{FilterType, resize};
use image::{Rgba, RgbaImage};
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::collections::HashMap;

macro_rules! masters {
    ($($name:literal),* $(,)?) => {
        const MASTERS: &[(&str, &[u8])] = &[$(($name, include_bytes!(concat!("../../ui/panels/kiln-art/", $name, ".png")))),*];
    };
}

masters!(
    "kiln_body",
    "kiln_fire",
    "kiln_front",
    "kiln_door",
    "spill",
    "shadow",
    "plank",
    "plank_gold",
    "ledge",
    "mirror",
    "spark",
    "hat_beret",
    "hat_sprout",
    "hat_teapot",
    "p_beret",
    "p_beret_raw",
    "p_wink",
    "p_wink_raw",
    "p_celadon",
    "p_celadon_raw",
    "p_blush",
    "p_blush_raw",
    "p_teapot",
    "p_teapot_raw",
    "p_honey",
    "p_honey_raw",
    "p_sprout",
    "p_sprout_raw",
    "p_starry",
    "p_starry_raw",
);

/// Colours of the pieces she can wear (look.css): the same in every theme.
const BLUSH: [u32; 2] = [0xFFFC_DDD4, 0xFFF1_C0B5];
const CELADON: [u32; 2] = [0x6B8F_B9A2, 0x556F_A38A];
const CRACK: u32 = 0xB246_7A64;
const HONEY: [u32; 2] = [0x66F2_A53A, 0x59D9_821E];
const DRIP: [u32; 2] = [0xFFEA_9A28, 0xFFC9_700F];

/// A face at its pixel size in the colours of a theme.
type FaceKey = (Face, u32, u32, &'static str);

thread_local! {
    /// The decoded masters, premultiplied.
    static DECODED: RefCell<HashMap<&'static str, RgbaImage>> = RefCell::default();
    static SIZED: RefCell<HashMap<(&'static str, u32, u32), Image>> = RefCell::default();
    static FACES: RefCell<HashMap<FaceKey, Image>> = RefCell::default();
}

fn decode(name: &str) -> Option<(&'static str, RgbaImage)> {
    let (key, bytes) = MASTERS.iter().find(|m| m.0 == name)?;
    let mut picture = image::load_from_memory(bytes).ok()?.to_rgba8();
    // Premultiplied before the resize, or clear pixels leave a dark or light fringe.
    for p in picture.pixels_mut() {
        let a = u32::from(p.0[3]);
        for c in &mut p.0[..3] {
            *c = (u32::from(*c) * a / 255) as u8;
        }
    }
    Some((key, picture))
}

fn to_slint(picture: &RgbaImage) -> Image {
    Image::from_rgba8_premultiplied(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(picture.as_raw(), picture.width(), picture.height()))
}

/// The picture `name` at w x h logical px on a screen of this scale; an empty image for an unknown name.
pub fn picture(name: &str, w: f32, h: f32, scale: f32) -> Image {
    let Some(key) = MASTERS.iter().find(|m| m.0 == name).map(|m| m.0) else { return Image::default() };
    let (pw, ph) = ((w * scale).round().max(1.0) as u32, (h * scale).round().max(1.0) as u32);
    if let Some(found) = SIZED.with_borrow(|c| c.get(&(key, pw, ph)).cloned()) {
        return found;
    }
    let image = DECODED.with_borrow_mut(|c| {
        if !c.contains_key(key) {
            let (k, picture) = decode(key)?;
            c.insert(k, picture);
        }
        c.get(key).map(|m| to_slint(&resize(m, pw, ph, FilterType::Triangle)))
    });
    let image = image.unwrap_or_default();
    SIZED.with_borrow_mut(|c| c.insert((key, pw, ph), image.clone()));
    image
}

/// Drops the decoded and the sized pictures.
pub fn forget() {
    DECODED.take();
    SIZED.take();
    FACES.take();
}

/// What the Mimi in the panel wears and how she looks.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Face {
    pub blush: bool,
    /// 0 none, 1 celadon, 2 honey.
    pub glaze: u8,
    /// Worn moods: they show while the eyes are open.
    pub wink: bool,
    pub starry: bool,
    pub eyes: Eyes,
}

/// Her plate with the beads, w x h logical px (the plate keeps 84 x 40).
pub fn face(look: Face, w: f32, h: f32, scale: f32, theme: &Theme) -> Image {
    let (pw, ph) = ((w * scale).round().max(1.0) as u32, (h * scale).round().max(1.0) as u32);
    let key = (look, pw, ph, theme.id);
    if let Some(found) = FACES.with_borrow(|c| c.get(&key).cloned()) {
        return found;
    }
    let image = to_slint(&bake(look, pw, ph, theme));
    FACES.with_borrow_mut(|c| {
        // Some 20 looks show in one visit; a theme change makes new ones.
        if c.len() >= 40 {
            c.clear();
        }
        c.insert(key, image.clone());
    });
    image
}

/// Straight colour 0xAARRGGBB, its alpha times `k`, over a premultiplied pixel.
fn over(below: &mut [f32; 4], argb: u32, k: f32) {
    let [a, r, g, b] = argb.to_be_bytes().map(|v| f32::from(v) / 255.0);
    let a = a * k.clamp(0.0, 1.0);
    for (i, v) in [r, g, b, 1.0].into_iter().enumerate() {
        below[i] = v * a + below[i] * (1.0 - a);
    }
}

/// Between two colours, channel by channel.
fn mix(a: u32, b: u32, k: f32) -> u32 {
    let k = k.clamp(0.0, 1.0);
    let (a, b) = (a.to_be_bytes(), b.to_be_bytes());
    u32::from_be_bytes(std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * k).round() as u8))
}

/// Distance to a rounded box around (cx, cy); below 0 inside.
fn boxed(x: f32, y: f32, cx: f32, cy: f32, w: f32, h: f32, r: f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0);
    let (qx, qy) = ((x - cx).abs() - (w / 2.0 - r), (y - cy).abs() - (h / 2.0 - r));
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn oval(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    (((x - cx) / rx).hypot((y - cy) / ry) - 1.0) * rx.min(ry)
}

fn segment(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let k = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-4)).clamp(0.0, 1.0);
    (x - a.0 - k * dx).hypot(y - a.1 - k * dy)
}

/// The crack lines of the celadon glaze, in the two edge strips of the 84 x 40 plate: nothing crosses a bead.
const CRACKS: [&[(f32, f32)]; 3] = [&[(2.0, 9.0), (7.0, 12.0), (6.0, 17.0), (11.0, 19.0)], &[(7.0, 12.0), (4.0, 19.0), (9.0, 23.0), (7.0, 28.0)], &[(11.0, 19.0), (13.0, 26.0), (9.0, 30.0)]];

/// The plate at (x, y) of its 84 x 40 units: the clay (`base`), then the glaze over it.
fn plate_layers(p: &mut [f32; 4], (blush, glaze): (bool, u8), (x, y): (f32, f32), unit: f32, t: &Theme, base: bool) {
    let cover = |d: f32| (0.5 - d * unit).clamp(0.0, 1.0);
    if base {
        let (top, low) = if blush { (BLUSH[0], BLUSH[1]) } else { (t.face, t.face_lo) };
        over(p, mix(top, low, y / 40.0), 1.0);
        over(p, 0xFFFF_FFFF, 0.9 * (1.0 - ((x - 25.0) / 76.0).hypot((y - 4.0) / 32.0) / 0.7));
        for cx in [12.0, 72.0] {
            over(p, t.cheek, 1.2 * (1.0 - ((x - cx) / 7.0).hypot((y - 27.0) / 4.5)));
        }
    }
    if glaze > 0 {
        let [hi, lo] = if glaze == 1 { CELADON } else { HONEY };
        over(p, mix(hi, lo, y / 40.0), 1.0);
        over(p, 0x8CFF_FFFF, 1.0 - ((x - 20.0) / 76.0).hypot((y - 2.0) / 28.0) / 0.58);
    }
    if glaze == 1 {
        let mirrored = x.min(84.0 - x);
        let near = CRACKS.iter().flat_map(|line| line.windows(2)).map(|s| segment(mirrored, y, s[0], s[1])).fold(f32::MAX, f32::min);
        over(p, CRACK, cover(near - 0.3));
    }
    if glaze == 2 {
        // The honey drip at the top right.
        over(p, mix(DRIP[0], DRIP[1], y / 18.0), cover(boxed(x, y, 74.0, 7.0, 6.5, 22.0, 3.2)));
    }
}

/// What the real pet lays over its own plate for a tint or a glaze, pw x ph pixels, premultiplied.
pub fn plate_overlay(blush: bool, glaze: u8, (pw, ph): (u32, u32), t: &Theme) -> RgbaImage {
    let unit = pw as f32 / 84.0;
    RgbaImage::from_fn(pw, ph, |i, j| {
        let (x, y) = ((i as f32 + 0.5) / unit, (j as f32 + 0.5) * 40.0 / ph as f32);
        let mut p = [0.0; 4];
        // A tint is a new clay; a glaze alone lies on the clay that is there.
        plate_layers(&mut p, (blush, glaze), (x, y), unit, t, blush);
        let c = (0.5 - boxed(x, y, 42.0, 20.0, 84.0, 40.0, 20.0) * unit).clamp(0.0, 1.0);
        Rgba(p.map(|v| (v * c * 255.0).round().clamp(0.0, 255.0) as u8))
    })
}

/// A worn hat at its pixel size, premultiplied. Nothing is kept: the pet holds its own copy.
pub fn hat_pixels(hat: u8, (pw, ph): (u32, u32)) -> Option<RgbaImage> {
    let name = *["hat_beret", "hat_sprout", "hat_teapot"].get(usize::from(hat).checked_sub(1)?)?;
    Some(resize(&decode(name)?.1, pw, ph, FilterType::Triangle))
}

fn bake(look: Face, pw: u32, ph: u32, t: &Theme) -> RgbaImage {
    // Plate units: 84 x 40.
    let unit = pw as f32 / 84.0;
    RgbaImage::from_fn(pw, ph, |i, j| {
        let (x, y) = ((i as f32 + 0.5) / unit, (j as f32 + 0.5) * 40.0 / ph as f32);
        let cover = |d: f32| (0.5 - d * unit).clamp(0.0, 1.0);
        let mut p = [0.0; 4];
        plate_layers(&mut p, (look.blush, look.glaze), (x, y), unit, t, true);
        for side in [-1.0f32, 1.0] {
            let (cx, cy) = (42.0 + side * 18.0, 20.0);
            let wink = look.wink && side < 0.0 && look.eyes == Eyes::Open;
            let arc = match look.eyes {
                _ if wink => -1.0,
                Eyes::Happy => -1.0,
                Eyes::Sleepy => 1.0,
                _ => 0.0,
            };
            if arc != 0.0 {
                // Half a ring: ^ (happy, wink) or u (sleepy).
                let ring = (oval(x, y, cx, cy - arc * 2.0, 8.0, 7.0)).abs() - 1.6;
                let half = (y - (cy - arc * 2.0)) * -arc;
                over(&mut p, t.bead, cover(ring.max(half)));
                continue;
            }
            let grow = if look.eyes == Eyes::Surprised { 1.15 } else { 1.0 };
            let (rx, ry) = (7.0 * grow, 10.0 * grow);
            let lid = if look.eyes == Eyes::Focused { cy - ry * 0.16 - y } else { -1.0 };
            let inside = cover(oval(x, y, cx, cy, rx, ry).max(lid));
            over(&mut p, t.bead, inside);
            over(&mut p, t.bead_glow, inside * (1.0 - ((x - cx) / 9.8).hypot((y - cy - 8.4) / 10.0) / 0.7));
            if look.starry && look.eyes == Eyes::Open {
                // A four-point star in each bead.
                let (dx, dy) = (((x - cx) / 5.2).abs(), ((y - cy) / 5.2).abs());
                over(&mut p, 0xFFFF_FFFF, inside * cover((dx.sqrt() + dy.sqrt() - 1.0) * 2.0));
            } else if look.eyes != Eyes::Focused {
                over(&mut p, 0xFFFF_FFFF, cover(oval(x, y, cx - 1.3, cy - 4.4, 2.9, 3.0)));
                over(&mut p, 0xFFFF_FFFF, 0.9 * cover(oval(x, y, cx + 3.2, cy + 5.1, 1.3, 1.3)));
            }
        }
        let edge = boxed(x, y, 42.0, 20.0, 84.0, 40.0, 20.0);
        // The rim of the theme, as on the real pet: it holds a white face off a white panel.
        over(&mut p, t.face_ring, cover(edge) * (1.0 - cover(edge + 1.2)));
        // A soft edge along the bottom.
        over(&mut p, t.face_edge, cover(edge) * (1.0 - cover(boxed(x, y + 2.0, 42.0, 20.0, 84.0, 40.0, 20.0))));
        let c = cover(edge);
        Rgba(p.map(|v| (v * c * 255.0).round().clamp(0.0, 255.0) as u8))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::THEMES;

    const PLAIN: Face = Face { blush: false, glaze: 0, wink: false, starry: false, eyes: Eyes::Open };

    #[test]
    fn every_master_decodes_and_every_piece_has_art() {
        for (name, _) in MASTERS {
            assert!(decode(name).is_some(), "{name}");
        }
        for p in super::super::rules::table() {
            for name in [format!("p_{}", p.id), format!("p_{}_raw", p.id)] {
                assert!(MASTERS.iter().any(|m| m.0 == name), "{name}");
            }
            assert!(p.kind != "hat" || MASTERS.iter().any(|m| m.0 == format!("hat_{}", p.id)), "{}", p.id);
        }
    }

    #[test]
    fn a_picture_has_the_pixels_of_the_screen() {
        let image = picture("p_beret", 32.0, 32.0, 1.5);
        assert_eq!((image.size().width, image.size().height), (48, 48));
        assert_eq!(picture("nothing", 8.0, 8.0, 1.0).size().width, 0);
    }

    #[test]
    fn each_look_changes_the_face_and_the_corners_stay_clear() {
        let plain = bake(PLAIN, 84, 40, &THEMES[0]);
        assert_eq!(plain.get_pixel(0, 0).0[3], 0);
        let looks = [
            Face { blush: true, ..PLAIN },
            Face { glaze: 1, ..PLAIN },
            Face { glaze: 2, ..PLAIN },
            Face { wink: true, ..PLAIN },
            Face { starry: true, ..PLAIN },
            Face { eyes: Eyes::Happy, ..PLAIN },
            Face { eyes: Eyes::Sleepy, ..PLAIN },
            Face { eyes: Eyes::Surprised, ..PLAIN },
            Face { eyes: Eyes::Focused, ..PLAIN },
        ];
        for look in looks {
            let other = bake(look, 84, 40, &THEMES[0]);
            assert_ne!(other, plain, "{look:?}");
            assert!(other.pixels().all(|p| p.0[0] <= p.0[3] && p.0[1] <= p.0[3]), "premultiplied {look:?}");
        }
    }
}
