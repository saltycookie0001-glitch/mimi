//! The brushes of one render target (gradient stops of styles.css, colours of the theme).

use super::pt;
use crate::theme::Theme;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::*;
use windows::core::Result;

/// A theme colour (0xAARRGGBB) with its alpha; a literal (0xRRGGBB) with alpha 0 is opaque.
fn argb(argb: u32) -> D2D1_COLOR_F {
    let c = |shift: u32| ((argb >> shift) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r: c(16), g: c(8), b: c(0), a: c(24) }
}

fn rgb(hex: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { a, ..argb(hex) }
}

fn alpha(argb: u32) -> f32 {
    (argb >> 24) as f32 / 255.0
}

pub struct Brushes {
    pub body: ID2D1LinearGradientBrush,
    pub sheen: ID2D1RadialGradientBrush,
    pub lip: ID2D1SolidColorBrush,
    /// The draw sets where it starts: under the shoulder.
    pub rim: ID2D1LinearGradientBrush,
    /// The edge around the face on light clay; fully clear on dark.
    pub face_ring: ID2D1SolidColorBrush,
    pub drop: ID2D1SolidColorBrush,
    pub face_drop: ID2D1SolidColorBrush,
    pub face: ID2D1LinearGradientBrush,
    pub face_shine: ID2D1RadialGradientBrush,
    pub face_top: ID2D1SolidColorBrush,
    pub face_bottom: ID2D1SolidColorBrush,
    pub cheek_left: ID2D1RadialGradientBrush,
    pub cheek_right: ID2D1RadialGradientBrush,
    pub bead: ID2D1SolidColorBrush,
    pub eye_glow: ID2D1RadialGradientBrush,
    pub glint: ID2D1SolidColorBrush,
    pub glint_small: ID2D1SolidColorBrush,
    pub lamp: ID2D1SolidColorBrush,
    /// The progress of a focus round (mimi-1.2: the accent).
    pub line: ID2D1SolidColorBrush,
    /// The selected slot of a section row, under the face.
    pub pill: ID2D1SolidColorBrush,
    /// Opaque: each ring of a soft shadow sets its own opacity.
    pub body_shadow: ID2D1SolidColorBrush,
    pub face_shadow: ID2D1SolidColorBrush,
}

impl Brushes {
    pub fn new(rt: &ID2D1RenderTarget, t: &Theme) -> Result<Self> {
        let stops = |list: &[(f32, D2D1_COLOR_F)]| {
            let v: Vec<D2D1_GRADIENT_STOP> = list.iter().map(|&(position, color)| D2D1_GRADIENT_STOP { position, color }).collect();
            // SAFETY: `v` lives for the call.
            unsafe { rt.CreateGradientStopCollection(&v, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
        };
        let linear = |y0, y1, list: &[(f32, D2D1_COLOR_F)]| {
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt(0.0, y0), endPoint: pt(0.0, y1) };
            // SAFETY: plain resource creation.
            unsafe { rt.CreateLinearGradientBrush(&p, None, &stops(list)?) }
        };
        let radial = |x, y, rx, ry, list: &[(f32, D2D1_COLOR_F)]| {
            let p = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: pt(x, y), gradientOriginOffset: pt(0.0, 0.0), radiusX: rx, radiusY: ry };
            // SAFETY: plain resource creation.
            unsafe { rt.CreateRadialGradientBrush(&p, None, &stops(list)?) }
        };
        let solid = |color: D2D1_COLOR_F| {
            // SAFETY: plain resource creation.
            unsafe { rt.CreateSolidColorBrush(&color, None) }
        };
        // `hex` fading from alpha `a` to none at `end`.
        let glow = |hex, a, end| [(0.0, rgb(hex, a)), (end, rgb(hex, 0.0))];
        let blush = alpha(t.cheek);
        let cheek = |x| radial(x, 29.0, 5.0, 3.0, &[(0.0, argb(t.cheek)), (0.5, rgb(t.cheek, 0.625 * blush)), (1.0, rgb(t.cheek, 0.0))]);
        Ok(Self {
            body: linear(0.0, 56.0, &[(0.0, argb(t.band)), (1.0, argb(t.ink))])?,
            sheen: radial(26.4, 0.0, 92.4, 20.0, &glow(t.sheen, alpha(t.sheen), 0.7))?,
            lip: solid(argb(t.body_lip))?,
            // On White the light rim fades in; on the other themes it is one colour.
            rim: linear(0.0, 1.0, &[(0.0, if t.id == "white" { rgb(t.rim, 0.0) } else { argb(t.rim) }), (1.0, argb(t.rim))])?,
            face_ring: solid(argb(t.face_ring))?,
            drop: solid(argb(t.lip))?,
            face_drop: solid(argb(t.face_drop))?,
            face: linear(5.0, 35.0, &[(0.0, argb(t.face)), (1.0, argb(t.face_lo))])?,
            face_shine: radial(53.6, 8.0, 55.8, 24.0, &glow(0xFFFFFF, 1.0, 0.7))?,
            face_top: solid(argb(t.face_top))?,
            face_bottom: solid(argb(t.face_edge))?,
            cheek_left: cheek(42.5)?,
            cheek_right: cheek(89.5)?,
            bead: solid(argb(t.bead))?,
            // Relative to the eye centre (the 10x13 box starts at -5, -6.5).
            eye_glow: radial(0.0, 5.46, 7.0, 6.5, &glow(t.bead_glow, 1.0, 0.7))?,
            glint: solid(rgb(0xFFFFFF, 1.0))?,
            glint_small: solid(rgb(0xFFFFFF, 0.8))?,
            lamp: solid(rgb(t.lamp, 0.9))?,
            line: solid(argb(t.am))?,
            pill: solid(argb(t.pill))?,
            body_shadow: solid(rgb(t.body_shadow, 1.0))?,
            face_shadow: solid(rgb(t.face_shadow, 1.0))?,
        })
    }
}
