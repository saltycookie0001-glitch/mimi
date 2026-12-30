//! The pictures of what she wears from the Kiln, at the pixels of this surface: a layer over the plate for a tint or
//! a glaze, and the hat (mimi-1.2/src/styles/look.css). Made when first drawn; a new surface or theme makes them anew.

use super::Wear;
use super::shapes::rect;
use crate::log::note;
use crate::panels::kiln::{hat_pixels, plate_overlay};
use crate::theme::Theme;
use image::RgbaImage;
use std::cell::RefCell;
use windows::Win32::Graphics::Direct2D::Common::{D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::Result;

/// A bitmap and what it was made for: the piece and its pixels.
type Kept = RefCell<Option<((u8, bool, u32, u32), ID2D1Bitmap)>>;

pub struct Pictures {
    /// Pixels per logical px.
    pub scale: f32,
    plate: Kept,
    hat: Kept,
}

fn upload(rt: &ID2D1RenderTarget, picture: &RgbaImage) -> Result<ID2D1Bitmap> {
    let mut pixels = picture.as_raw().clone();
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    let size = D2D_SIZE_U { width: picture.width(), height: picture.height() };
    let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
    // SAFETY: `pixels` holds width * height * 4 bytes and lives for the call, which copies them.
    unsafe { rt.CreateBitmap(size, Some(pixels.as_ptr().cast()), size.width * 4, &props) }
}

fn draw(rt: &ID2D1RenderTarget, kept: &Kept, key: (u8, bool, u32, u32), make: impl FnOnce() -> Option<RgbaImage>, at: (f32, f32, f32, f32), alpha: f32) {
    let mut kept = kept.borrow_mut();
    if kept.as_ref().is_none_or(|k| k.0 != key) {
        *kept = make().and_then(|p| upload(rt, &p).map_err(|e| note!("piece not drawn: {e}")).ok()).map(|b| (key, b));
    }
    if let Some((_, bitmap)) = kept.as_ref() {
        // SAFETY: the bitmap belongs to `rt`, and the caller has called BeginDraw.
        unsafe { rt.DrawBitmap(bitmap, Some(&rect(at.0, at.1, at.2, at.3)), alpha, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) };
    }
}

impl Pictures {
    pub fn new(scale: f32) -> Self {
        Self { scale, plate: Kept::default(), hat: Kept::default() }
    }

    fn pixels(&self, w: f32, h: f32) -> (u32, u32) {
        ((w * self.scale).round().max(1.0) as u32, (h * self.scale).round().max(1.0) as u32)
    }

    /// Over the plate, in its own units (35, 5, 62 x 30). `k`: 0 closed, 1 the panel face. The pictures have one of
    /// the two sizes, never one for each frame of the way; Direct2D scales between.
    pub fn plate(&self, rt: &ID2D1RenderTarget, wear: Wear, k: f32, theme: &Theme) {
        if !wear.blush && wear.glaze == 0 {
            return;
        }
        let end = k.round();
        let size = self.pixels(62.0 + 22.0 * end, 30.0 + 10.0 * end);
        draw(rt, &self.plate, (wear.glaze, wear.blush, size.0, size.1), || Some(plate_overlay(wear.blush, wear.glaze, size, theme)), (35.0, 5.0, 62.0, 30.0), 1.0);
    }

    /// The hat on the plate: 31 % of its width, a little above its top. `dy`: how far it is below that place, as a
    /// part of its height.
    pub fn hat(&self, rt: &ID2D1RenderTarget, hat: u8, k: f32, dy: f32, alpha: f32) {
        // The picture has room around the hat for its tilt: 288 x 224 for a hat of 288 x 160, 32 px down.
        let w = 0.31 * 62.0;
        let h = w * 224.0 / 288.0;
        let top = 5.0 - 30.0 * (0.07 + 0.05 * k) - w * 32.0 / 288.0 + dy * w * 160.0 / 288.0;
        let end = k.round();
        let size = self.pixels(w * (1.0 + end * 22.0 / 62.0), h * (1.0 + end / 3.0));
        draw(rt, &self.hat, (hat, false, size.0, size.1), || hat_pixels(hat, size), (35.0 + 0.05 * 62.0, top, w, h), alpha);
    }
}
