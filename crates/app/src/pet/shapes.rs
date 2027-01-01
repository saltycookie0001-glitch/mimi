//! Direct2D geometries, in logical px. The body is built for its size with (0, 0) at its top left;
//! the face plate is built 62 x 30 around (66, 20), and a transform places it.

pub mod brushes;

use super::maths::shadow_rings;
use crate::motion::{CLOSED, TUCKED_HOVER};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::core::{Interface, Result};
use windows_numerics::{Matrix3x2, Vector2};

pub fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }
}

/// Stroked 1 px rounded rectangles that make one soft shadow: (shape, alpha). They reach far above the canvas,
/// so only the bottom corners show.
pub type Rings = Vec<(D2D1_ROUNDED_RECT, f32)>;

/// The shadow of a shape whose bottom corners are round (or, for the face plate, a pill at `top`).
fn rings((x, y, w, h, r): (f32, f32, f32, f32, f32), alpha: f64, blur: f64) -> Rings {
    shadow_rings(alpha, blur)
        .into_iter()
        .map(|(d, a)| {
            let d = d as f32;
            let shape = D2D1_ROUNDED_RECT { rect: rect(x - d, y - d, w + 2.0 * d, h + 2.0 * d), radiusX: r + d, radiusY: r + d };
            (shape, a)
        })
        .collect()
}

pub struct Body {
    pub size: (f32, f32, f32),
    /// With its shoulders; the other shapes keep to the body.
    pub body: ID2D1PathGeometry,
    pub drop: ID2D1PathGeometry,
    pub lip: ID2D1PathGeometry,
    pub rim_left: ID2D1PathGeometry,
    pub rim_right: ID2D1PathGeometry,
    /// 0 4px 6px
    pub shadow: Rings,
}

impl Body {
    /// `shade` is the alpha of the soft shadow.
    pub fn new(factory: &ID2D1Factory, (w, h, r): (f32, f32, f32), shade: f64) -> Result<Self> {
        let s = shoulder(h, r);
        let body = tab(factory, 0.0, 0.0, w, h, r, s)?;
        let plain = tab(factory, 0.0, 0.0, w, h, r, 0.0)?;
        // The rims start under the shoulders: no line between a shoulder and the body.
        let side = tab(factory, 0.0, s, w, h - s, r, 0.0)?;
        // CSS inset shadow without blur: the shape minus a shifted copy of itself.
        // The top is far above the canvas.
        let shadow = rings((0.0, 4.0 - h, w, 2.0 * h, r), shade, 6.0);
        let drop = tab(factory, 0.0, 3.0, w, h, r, 0.0)?;
        let (lip, rim_left, rim_right) = (minus(factory, &plain, 0.0, -3.0)?, minus(factory, &side, 1.0, 0.0)?, minus(factory, &side, -1.0, 0.0)?);
        Ok(Self { size: (w, h, r), drop, lip, rim_left, rim_right, shadow, body })
    }
}

pub struct Face {
    pub face: ID2D1PathGeometry,
    pub drop: ID2D1PathGeometry,
    pub top: ID2D1PathGeometry,
    pub bottom: ID2D1PathGeometry,
    /// 0 3px 4px on dark clay, 0 5px 9px 1px on light.
    pub shadow: Rings,
    pub arc: ID2D1PathGeometry,
    /// The four-point star of the Starry mood, around (0, 0) of an eye.
    pub star: ID2D1PathGeometry,
}

impl Face {
    pub fn new(factory: &ID2D1Factory, shade: f64, light: bool) -> Result<Self> {
        let face = pill(factory, 35.0, 5.0, 62.0, 30.0)?;
        let shadow = if light { rings((34.0, 9.0, 64.0, 32.0, 16.0), shade, 9.0) } else { rings((35.0, 8.0, 62.0, 30.0, 15.0), shade, 4.0) };
        Ok(Self {
            drop: pill(factory, 35.0, 7.0, 62.0, 30.0)?,
            top: minus(factory, &face, 0.0, 2.0)?,
            bottom: minus(factory, &face, 0.0, -3.0)?,
            arc: arc(factory)?,
            star: star(factory)?,
            shadow,
            face,
        })
    }
}

fn build(factory: &ID2D1Factory, fill: impl FnOnce(&ID2D1GeometrySink) -> Result<()>) -> Result<ID2D1PathGeometry> {
    // SAFETY: a new path geometry and its sink, closed before use.
    unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        fill(&sink.cast()?)?;
        sink.Close()?;
        Ok(path)
    }
}

fn quarter(sink: &ID2D1GeometrySink, to: Vector2, r: f32) {
    let arc = D2D1_ARC_SEGMENT { point: to, size: D2D_SIZE_F { width: r, height: r }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: D2D1_ARC_SIZE_SMALL };
    // SAFETY: the sink is inside a figure.
    unsafe { sink.AddArc(&arc) };
}

/// The radius of the concave corners where the body meets the top edge: none on the tucked line.
pub fn shoulder(h: f32, r: f32) -> f32 {
    let on = ((h - TUCKED_HOVER.h) / (CLOSED.h - 4.0 - TUCKED_HOVER.h)).clamp(0.0, 1.0);
    (6.0 * on).min(h - r.clamp(0.0, h))
}

/// A rectangle with only the bottom corners round; `s` > 0 adds a concave corner outside it at each top corner.
fn tab(factory: &ID2D1Factory, x: f32, y: f32, w: f32, h: f32, r: f32, s: f32) -> Result<ID2D1PathGeometry> {
    let (right, bottom, r) = (x + w, y + h, r.clamp(0.0, h));
    build(factory, |sink| {
        // A quarter the other way round: the corner is cut out.
        let hollow = |to| {
            let arc =
                D2D1_ARC_SEGMENT { point: to, size: D2D_SIZE_F { width: s, height: s }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, arcSize: D2D1_ARC_SIZE_SMALL };
            // SAFETY: the sink is inside a figure.
            unsafe { sink.AddArc(&arc) };
        };
        // SAFETY: one closed figure.
        unsafe {
            sink.BeginFigure(pt(x - s, y), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(pt(right + s, y));
            if s > 0.0 {
                hollow(pt(right, y + s));
            }
            sink.AddLine(pt(right, bottom - r));
            quarter(sink, pt(right - r, bottom), r);
            sink.AddLine(pt(x + r, bottom));
            quarter(sink, pt(x, bottom - r), r);
            if s > 0.0 {
                sink.AddLine(pt(x, y + s));
                hollow(pt(x - s, y));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
        Ok(())
    })
}

/// A rectangle with half circle ends.
fn pill(factory: &ID2D1Factory, x: f32, y: f32, w: f32, h: f32) -> Result<ID2D1PathGeometry> {
    let (right, bottom, r) = (x + w, y + h, h / 2.0);
    build(factory, |s| {
        // SAFETY: one closed figure.
        unsafe {
            s.BeginFigure(pt(x + r, y), D2D1_FIGURE_BEGIN_FILLED);
            s.AddLine(pt(right - r, y));
            quarter(s, pt(right, y + r), r);
            quarter(s, pt(right - r, bottom), r);
            s.AddLine(pt(x + r, bottom));
            quarter(s, pt(x, y + r), r);
            quarter(s, pt(x + r, y), r);
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
        Ok(())
    })
}

fn minus(factory: &ID2D1Factory, a: &ID2D1PathGeometry, dx: f32, dy: f32) -> Result<ID2D1PathGeometry> {
    let shift = Matrix3x2::translation(dx, dy);
    build(factory, |s| {
        // SAFETY: both geometries come from the same factory.
        unsafe { a.CombineWithGeometry(a, D2D1_COMBINE_MODE_EXCLUDE, Some(&shift), 0.05, s) }
    })
}

/// The sleeping eye around (0, 0): a 12x6 box with a 2.5 px border on left, right and bottom, i.e. a half ring.
fn arc(factory: &ID2D1Factory) -> Result<ID2D1PathGeometry> {
    build(factory, |s| {
        // SAFETY: one closed figure.
        unsafe {
            s.BeginFigure(pt(6.0, -3.0), D2D1_FIGURE_BEGIN_FILLED);
            quarter(s, pt(0.0, 3.0), 6.0);
            quarter(s, pt(-6.0, -3.0), 6.0);
            s.AddLine(pt(-3.5, -3.0));
            let back = |to, r| {
                s.AddArc(&D2D1_ARC_SEGMENT {
                    point: to,
                    size: D2D_SIZE_F { width: r, height: r },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                })
            };
            back(pt(0.0, 0.5), 3.5);
            back(pt(3.5, -3.0), 3.5);
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
        Ok(())
    })
}

/// A star with four points and curved-in sides, radius 4.
fn star(factory: &ID2D1Factory) -> Result<ID2D1PathGeometry> {
    build(factory, |s| {
        // SAFETY: one closed figure.
        unsafe {
            s.BeginFigure(pt(0.0, -4.0), D2D1_FIGURE_BEGIN_FILLED);
            for (x, y) in [(1.1, -1.1), (4.0, 0.0), (1.1, 1.1), (0.0, 4.0), (-1.1, 1.1), (-4.0, 0.0), (-1.1, -1.1)] {
                s.AddLine(pt(x, y));
            }
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
        Ok(())
    })
}
