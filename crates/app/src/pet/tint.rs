//! The colour wash on the body (board C): a soft colour from the left that is gone at 75 % of the line (1, .35) of the
//! box. One dithered bitmap of the colour over the theme's ink, baked once at the largest body and stretched to the
//! body of the moment.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Graphics::Direct2D::Common::{D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::Result;
use windows_numerics::Matrix3x2;

/// The wash of one frame. The default is the theme's own colour.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Tint {
    /// 0xFFRRGGBB; None: the theme's colour.
    pub from: Option<u32>,
    /// The colour that fades in over `from`, and how much of it shows (0..1).
    pub to: Option<u32>,
    pub mix: f32,
    /// A ringing alarm keeps its own ground.
    pub off: bool,
    /// The level bars of the music strip; None: the theme's accent.
    pub bars: Option<u32>,
}

const BAYER: [u8; 64] = [
    0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22, //
    3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
];

/// How much of the colour lies at (u, v) of the box, 0..1 both ways.
fn alpha_at(u: f32, v: f32) -> f32 {
    (1.0 - (u + 0.35 * v) / 1.1225 / 0.75).clamp(0.0, 1.0)
}

/// Opaque BGRA pixels: ink with the colour over it, ordered dithering.
fn bake(colour: u32, ink: u32, w: u32, h: u32) -> Vec<u8> {
    let channel = |c: u32, i: usize| ((c >> (8 * i)) & 0xFF) as f32;
    let mut out = vec![255u8; (w * h * 4) as usize];
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let a = alpha_at((x as f32 + 0.5) / w as f32, v);
            let d = (f32::from(BAYER[((y & 7) * 8 + (x & 7)) as usize]) + 0.5) / 64.0;
            let p = &mut out[((y * w + x) * 4) as usize..][..3];
            for (i, p) in p.iter_mut().enumerate() {
                *p = (channel(ink, i) + (channel(colour, i) - channel(ink, i)) * a + d) as u8;
            }
        }
    }
    out
}

/// Colour, ink, width and height in device px.
type Key = (u32, u32, u32, u32);

thread_local! {
    /// Outlives the painters: a window of a new size has a new one.
    static BAKED: RefCell<Vec<(Key, Rc<Vec<u8>>)>> = RefCell::default();
    static BAKES: Cell<u32> = const { Cell::new(0) };
}

fn pixels(key: Key) -> Rc<Vec<u8>> {
    BAKED.with_borrow_mut(|kept| {
        if let Some((_, found)) = kept.iter().find(|k| k.0 == key) {
            return found.clone();
        }
        if kept.len() >= 4 {
            kept.remove(0);
        }
        BAKES.set(BAKES.get() + 1);
        let made = Rc::new(bake(key.0, key.1, key.2, key.3));
        kept.push((key, made.clone()));
        made
    })
}

/// The largest body at rest, logical px.
fn largest() -> (f32, f32) {
    crate::panels::PANELS.iter().fold((0.0, 0.0), |(w, h), p| (p.w.max(w), p.h.max(h)))
}

/// The brushes of one render target: the two colours of a fade at most.
#[derive(Default)]
pub struct Wash(RefCell<Vec<(Key, ID2D1BitmapBrush)>>);

impl Wash {
    fn brush(&self, rt: &ID2D1RenderTarget, colour: u32, ink: u32, scale: f32) -> Result<ID2D1BitmapBrush> {
        let (w, h) = largest();
        let key = (colour, ink, (w * scale).ceil() as u32, (h * scale).ceil() as u32);
        let mut kept = self.0.borrow_mut();
        if let Some((_, brush)) = kept.iter().find(|k| k.0 == key) {
            return Ok(brush.clone());
        }
        let data = pixels(key);
        let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0 * scale, dpiY: 96.0 * scale };
        // SAFETY: the pixels live for the call.
        let brush = unsafe {
            let bitmap = rt.CreateBitmap(D2D_SIZE_U { width: key.2, height: key.3 }, Some(data.as_ptr().cast()), key.2 * 4, &props)?;
            rt.CreateBitmapBrush(&bitmap, None, None)?
        };
        if kept.len() >= 2 {
            kept.remove(0);
        }
        kept.push((key, brush.clone()));
        Ok(brush)
    }

    /// Fills `body` (its box `w` x `h` at the origin) with the wash. What reaches outside the box takes the colour of
    /// the edge beside it. Call between BeginDraw and EndDraw.
    pub fn fill(&self, rt: &ID2D1RenderTarget, body: &ID2D1PathGeometry, (w, h): (f32, f32), tint: Tint, theme: (u32, u32), scale: f32) -> Result<()> {
        let (own, ink) = theme;
        if tint.off {
            return Ok(());
        }
        let (lw, lh) = largest();
        let from = tint.from.unwrap_or(own);
        let to = tint.to.unwrap_or(own);
        let mix = if to == from { 0.0 } else { tint.mix.clamp(0.0, 1.0) };
        for (colour, opacity) in [(from, if mix < 1.0 { 1.0 } else { 0.0 }), (to, mix)] {
            if opacity == 0.0 {
                continue;
            }
            let brush = self.brush(rt, colour, ink, scale)?;
            // SAFETY: the brush belongs to `rt`.
            unsafe {
                brush.SetTransform(&Matrix3x2 { m11: w / lw, m12: 0.0, m21: 0.0, m22: h / lh, m31: 0.0, m32: 0.0 });
                brush.SetOpacity(opacity);
                rt.FillGeometry(body, &brush, None);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub fn bakes() -> u32 {
    BAKES.get()
}
