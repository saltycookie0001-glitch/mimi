//! The draw function of the pet: the body (closed or grown into a panel), the face plate and the eyes. All numbers are
//! logical px. Look: mimi-1.2/src/styles.css and panels.css. From mimi-rust/src/draw.rs.

use super::Wear;
use super::dress::Pictures;
use super::maths::LID_STEPS;
use super::shapes::{Body, Face, Rings, brushes::Brushes, pt, rect, shoulder};
use super::strip;
use super::tint::{Tint, Wash};
use crate::motion::{CLOSED, Perch};
use crate::theme::Theme;
use std::cell::RefCell;
use windows::Win32::Graphics::Direct2D::*;
use windows::core::Result;
use windows_numerics::Matrix3x2;

/// Everything that can change on screen. An equal pose needs no new frame.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub look: (f32, f32),
    /// The eyelids, 0 open to maths::LID_STEPS shut.
    pub lid: u8,
    pub asleep: bool,
    /// The face only (a pet on the open panel).
    pub squish: (f32, f32),
    /// Width, height and radius of the body.
    pub body: (f32, f32, f32),
    /// 0 = closed face, 1 = panel face.
    pub face: f32,
    pub wear: Wear,
    /// The hat that shows (0 none), how far below its place (a part of its height) and its alpha.
    pub hat: (u8, f32, f32),
    /// A focus round: its progress in pixels along the bottom of the closed body.
    pub line: Option<u16>,
    /// The revision of the words on a strip (strip.rs); 0: none.
    pub strip: u32,
    /// The seat of a section row, and the pill on it (motion.rs).
    pub perch: Perch,
    pub tint: Tint,
}

/// The face on the body: its centre (x from the middle of the canvas, y from the top) and the `k` and size of the plate
/// and all on it. In the seat of a section row it is the small face of the closed size (board C).
#[derive(Clone, Copy)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub k: f32,
    size: f32,
}

pub fn place(body: (f32, f32, f32), k: f32, perch: Perch) -> Place {
    let (w, h, _) = body;
    let on = perch.on;
    let mix = |a: f32, b: f32| a + (b - a) * on;
    // Its place while the body is still narrow: never outside it.
    let room = (w / 2.0 - 30.0).max(0.0);
    Place { x: face_dx(body, k) + perch.seat.x.clamp(-room, room), y: mix(face_y(h, k), perch.seat.y), k: k * (1.0 - on), size: mix(face_size(h), SMALL) }
}

/// The height of a body on which the closed plate has its full 62 x 30, its centre 20 px down.
const FULL_H: f32 = 40.0;
/// The plate of the closed pet against that full size (board C).
const SMALL: f32 = 0.84;

/// How much of the way from the closed body to a full size plate: 0 closed, 1 from FULL_H up (the strips, the panels).
fn full(height: f32) -> f32 {
    ((height - CLOSED.h) / (FULL_H - CLOSED.h)).clamp(0.0, 1.0)
}

/// The size of the plate and of all on it.
fn face_size(height: f32) -> f32 {
    SMALL + (1.0 - SMALL) * full(height)
}

/// Centre of the face plate, in canvas y: 15.5 on the closed body, 22 on the 44 px strip, 28 on a panel.
pub fn face_y(height: f32, k: f32) -> f32 {
    let lift = ((height - FULL_H) / 2.0).clamp(0.0, 2.0) * (1.0 - k);
    15.5 + 4.5 * full(height) + 8.0 * k + lift
}

/// How far left of the middle the face sits: on the music strip its centre is 32 px from the body's left edge
/// (board C). It follows the body, so a strip that comes or goes slides it.
pub fn face_dx((w, h, _): (f32, f32, f32), k: f32) -> f32 {
    if !super::strip::face_left() {
        return 0.0;
    }
    let wide = ((w - CLOSED.w) / (super::strip::MUSIC_W - CLOSED.w)).clamp(0.0, 1.0);
    -(super::strip::MUSIC_W / 2.0 - 32.0) * wide * face_shown(h) * (1.0 - full(h)) * (1.0 - k)
}

/// The alpha of a theme colour.
fn shade(argb: u32) -> f64 {
    f64::from(argb >> 24) / 255.0
}

/// How much of the face shows: none on the tucked line, all of it on the closed body and its squash.
fn face_shown(height: f32) -> f32 {
    ((height - 14.0) / (CLOSED.h - 4.0 - 14.0)).clamp(0.0, 1.0)
}

/// While the body shrinks to the line: what follows is cut to the body and faded, until this is dropped.
struct Fade<'a>(Option<&'a ID2D1RenderTarget>);

impl<'a> Fade<'a> {
    fn new(rt: &'a ID2D1RenderTarget, shown: f32, pose: Pose, canvas_w: f32, shift: Matrix3x2) -> Self {
        if shown >= 1.0 {
            return Self(None);
        }
        let (w, h, _) = pose.body;
        let layer = D2D1_LAYER_PARAMETERS {
            contentBounds: rect((canvas_w - w) / 2.0, 0.0, w, h),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: shown,
            ..Default::default()
        };
        // SAFETY: between BeginDraw and EndDraw of `rt`; Drop pops the layer. No layer object is needed (Windows 8+).
        unsafe {
            rt.SetTransform(&shift);
            rt.PushLayer(&layer, None);
        }
        Self(Some(rt))
    }
}

impl Drop for Fade<'_> {
    fn drop(&mut self) {
        if let Some(rt) = self.0 {
            // SAFETY: the layer pushed in `new`.
            unsafe { rt.PopLayer() };
        }
    }
}

/// Half width, top and bottom of the area the eyes can reach.
pub fn eye_box(Place { y, k, .. }: Place) -> (f32, f32, f32) {
    (24.0 + 9.0 * k, y - 11.0 - 5.0 * k, y + 11.0 + 5.0 * k)
}

/// Static resources of one render target.
pub struct Painter {
    factory: ID2D1Factory,
    theme: &'static Theme,
    brushes: Brushes,
    face: Face,
    /// Rebuilt when the body changes size.
    body: RefCell<Body>,
    canvas_w: f32,
    pictures: Pictures,
    wash: Wash,
}

impl Painter {
    pub fn new(factory: &ID2D1Factory, rt: &ID2D1RenderTarget, canvas_w: f32, scale: f32, theme: &'static Theme) -> Result<Self> {
        let face = Face::new(factory, shade(theme.face_shadow), theme.light)?;
        let body = RefCell::new(Body::new(factory, (CLOSED.w, CLOSED.h, CLOSED.r), shade(theme.body_shadow))?);
        Ok(Self { factory: factory.clone(), theme, brushes: Brushes::new(rt, theme)?, face, body, canvas_w, pictures: Pictures::new(scale), wash: Wash::default() })
    }

    /// New colours and shadows; the caller draws everything again.
    pub fn set_theme(&mut self, rt: &ID2D1RenderTarget, theme: &'static Theme) -> Result<()> {
        *self = Self::new(&self.factory, rt, self.canvas_w, self.pictures.scale, theme)?;
        Ok(())
    }

    /// The squish of the face, from its top centre.
    fn squish(&self, pose: Pose) -> Matrix3x2 {
        let (sx, sy) = pose.squish;
        let at = place(pose.body, pose.face, pose.perch);
        let top = at.y - (15.0 + 5.0 * at.k) * at.size;
        Matrix3x2 { m11: sx, m12: 0.0, m21: 0.0, m22: sy, m31: (self.canvas_w / 2.0 + at.x) * (1.0 - sx), m32: top * (1.0 - sy) }
    }

    /// The whole picture. Call between BeginDraw and EndDraw.
    pub fn draw(&self, rt: &ID2D1RenderTarget, pose: Pose) -> Result<()> {
        self.draw_static(rt, pose)?;
        self.draw_top(rt, pose, Matrix3x2::identity());
        Ok(())
    }

    /// What moves over the kept picture: the eyes, and the hat over them.
    pub fn draw_top(&self, rt: &ID2D1RenderTarget, pose: Pose, shift: Matrix3x2) {
        let shown = face_shown(pose.body.1);
        if shown == 0.0 {
            return;
        }
        let _fade = Fade::new(rt, shown, pose, self.canvas_w, shift);
        self.draw_eyes(rt, pose, shift);
        let (hat, dy, alpha) = pose.hat;
        if hat > 0 {
            // SAFETY: as in `draw_static`.
            unsafe { rt.SetTransform(&(self.plate(pose) * shift)) };
            self.pictures.hat(rt, hat, place(pose.body, pose.face, pose.perch).k, dy, alpha);
        }
    }

    /// The plate is built 62 x 30 around (66, 20). Closed it shows at SMALL of that; on a panel it is 84 x 40.
    fn plate(&self, pose: Pose) -> Matrix3x2 {
        let at = place(pose.body, pose.face, pose.perch);
        let (sx, sy) = (at.size * (1.0 + at.k * (84.0 / 62.0 - 1.0)), at.size * (1.0 + at.k * (40.0 / 30.0 - 1.0)));
        let plate = Matrix3x2 { m11: sx, m12: 0.0, m21: 0.0, m22: sy, m31: self.canvas_w / 2.0 + at.x - 66.0 * sx, m32: at.y - 20.0 * sy };
        plate * self.squish(pose)
    }

    /// Everything except the eyes.
    pub fn draw_static(&self, rt: &ID2D1RenderTarget, pose: Pose) -> Result<()> {
        let (s, b) = (&self.face, &self.brushes);
        if self.body.borrow().size != pose.body {
            *self.body.borrow_mut() = Body::new(&self.factory, pose.body, shade(self.theme.body_shadow))?;
        }
        let body = self.body.borrow();
        let (w, h, _) = pose.body;
        let k = pose.face;
        // SAFETY: every resource belongs to `rt` or its factory, and the caller has called BeginDraw.
        unsafe {
            rt.SetTransform(&Matrix3x2::identity());
            rt.Clear(None);
            rt.SetTransform(&Matrix3x2::translation((self.canvas_w - w) / 2.0, 0.0));
            self.rings(rt, &body.shadow, &b.body_shadow);
            rt.FillGeometry(&body.drop, &b.drop, None);
            rt.FillGeometry(&body.body, &b.body, None);
            self.wash.fill(rt, &body.body, (w, h), pose.tint, (self.theme.tint, self.theme.ink), self.pictures.scale)?;
            b.sheen.SetCenter(pt(0.2 * w, 0.0));
            b.sheen.SetRadiusX(0.7 * w);
            b.sheen.SetRadiusY(0.5 * h.min(96.0));
            rt.FillGeometry(&body.body, &b.sheen, None);
            rt.FillGeometry(&body.lip, &b.lip, None);
            // The fade is as long as the shoulder; the tucked line has none (a length of 0 is no gradient).
            let under = shoulder(h, pose.body.2);
            b.rim.SetStartPoint(pt(0.0, under));
            b.rim.SetEndPoint(pt(0.0, under + under.max(0.01)));
            rt.FillGeometry(&body.rim_left, &b.rim, None);
            rt.FillGeometry(&body.rim_right, &b.rim, None);
            // 1 = closed or open, 0 = the tucked line.
            let shown = face_shown(h);
            // Mood lamp: the 26x3 bar on the bottom edge of the closed body only (styles.css: #mimi.card::after).
            // During a focus round its progress takes the place of the lamp.
            if let Some(pixels) = pose.line {
                let width = f32::from(pixels) / self.pictures.scale;
                rt.PushAxisAlignedClip(&rect(0.0, h - 3.0, width, 3.0), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                rt.FillGeometry(&body.body, &b.line, None);
                rt.PopAxisAlignedClip();
            } else if k == 0.0 && !(pose.strip != 0 && strip::no_lamp()) {
                // Tucked: the lamp takes 60 % of the line, a little faint (styles.css #mimi.tucked::after).
                let lamp = 26.0 + (0.6 * w - 26.0) * (1.0 - shown);
                b.lamp.SetOpacity(0.9 + 0.1 * shown);
                rt.FillRectangle(&rect((w - lamp) / 2.0, h - 3.0, lamp, 3.0), &b.lamp);
                b.lamp.SetOpacity(1.0);
            }
            if pose.strip != 0 {
                rt.SetTransform(&Matrix3x2::translation((self.canvas_w - strip::W) / 2.0, 0.0));
                strip::draw(rt, &self.factory, self.theme, strip::alpha(w, h, k));
            }
            if shown == 0.0 {
                return Ok(());
            }
            let _fade = Fade::new(rt, shown, pose, self.canvas_w, Matrix3x2::identity());

            self.pill(rt, pose);
            rt.SetTransform(&self.plate(pose));
            self.rings(rt, &s.shadow, &b.face_shadow);
            rt.FillGeometry(&s.drop, &b.face_drop, None);
            // Half of the 3 px line shows around the plate.
            rt.DrawGeometry(&s.face, &b.face_ring, 3.0, None);
            rt.FillGeometry(&s.face, &b.face, None);
            rt.FillGeometry(&s.face, &b.face_shine, None);
            for (brush, x) in [(&b.cheek_left, 42.5), (&b.cheek_right, 89.5)] {
                rt.FillEllipse(&ellipse(x, 29.0, 5.0, 3.0), brush);
            }
            self.pictures.plate(rt, pose.wear, place(pose.body, pose.face, pose.perch).k, self.theme);
            rt.FillGeometry(&s.top, &b.face_top, None);
            rt.FillGeometry(&s.bottom, &b.face_bottom, None);
        }
        Ok(())
    }

    /// The pill of the selected slot, under the face. It moves with her and stays inside the body.
    fn pill(&self, rt: &ID2D1RenderTarget, pose: Pose) {
        let Perch { seat, on } = pose.perch;
        if on == 0.0 {
            return;
        }
        let at = place(pose.body, pose.face, pose.perch);
        let (w, h, _) = pose.body;
        let (x, y) = (self.canvas_w / 2.0 + at.x + seat.left, at.y + seat.top);
        let shape = D2D1_ROUNDED_RECT { rect: rect(x, y, seat.w, seat.h), radiusX: seat.h / 2.0, radiusY: seat.h / 2.0 };
        // SAFETY: as in `draw_static`.
        unsafe {
            rt.SetTransform(&Matrix3x2::identity());
            rt.PushAxisAlignedClip(&rect((self.canvas_w - w) / 2.0 + 4.0, 0.0, w - 8.0, h - 4.0), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.brushes.pill.SetOpacity(on);
            rt.FillRoundedRectangle(&shape, &self.brushes.pill);
            rt.PopAxisAlignedClip();
        }
    }

    /// A countdown tick over the drawn picture: the digits, and the new piece of the round's line.
    pub fn draw_tick(&self, rt: &ID2D1RenderTarget, pose: Pose, digits: bool, line: Option<(u16, u16)>, shift: Matrix3x2) {
        let (w, h, _) = pose.body;
        if let Some((from, to)) = line {
            let body = self.body.borrow();
            let at = |pixels: u16| f32::from(pixels) / self.pictures.scale;
            // SAFETY: as in `draw_static`.
            unsafe {
                rt.SetTransform(&(Matrix3x2::translation((self.canvas_w - w) / 2.0, 0.0) * shift));
                rt.PushAxisAlignedClip(&rect(at(from), h - 3.0, at(to) - at(from), 3.0), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                rt.FillGeometry(&body.body, &self.brushes.line, None);
                rt.PopAxisAlignedClip();
            }
        }
        if digits {
            // SAFETY: as above.
            unsafe { rt.SetTransform(&(Matrix3x2::translation((self.canvas_w - strip::W) / 2.0, 0.0) * shift)) };
            strip::draw_tick(rt, &self.factory, self.theme);
        }
    }

    fn rings(&self, rt: &ID2D1RenderTarget, rings: &Rings, brush: &ID2D1SolidColorBrush) {
        for (shape, alpha) in rings {
            // SAFETY: as in `draw_static`.
            unsafe {
                brush.SetOpacity(*alpha);
                rt.DrawRoundedRectangle(shape, brush, 1.0, None);
            }
        }
    }

    /// The eyes, drawn around (0, 0) and placed. `shift` moves them for a render target bound to a part of the canvas.
    pub fn draw_eyes(&self, rt: &ID2D1RenderTarget, pose: Pose, shift: Matrix3x2) {
        let (s, b) = (&self.face, &self.brushes);
        let base = self.squish(pose) * shift;
        let at = place(pose.body, pose.face, pose.perch);
        let k = at.k;
        // Closed: 10x13 beads 23 apart. Panel: 14x20 beads 36 apart, and a longer look (panels.css --bw, --bh, --cd, --p).
        let shut = f32::from(pose.lid) / f32::from(LID_STEPS);
        // Sleeping eyes sit a little further apart.
        let small = at.size;
        let half_sep = (11.5 + if pose.asleep { shut } else { 0.0 } + 6.5 * k) * small;
        let reach = (1.0 + k / 3.0) * small;
        let size = (small * (1.0 + 0.4 * k), small * (1.0 + 7.0 / 13.0 * k));
        for side in [-1.0, 1.0] {
            let x = self.canvas_w / 2.0 + at.x + side * half_sep + pose.look.0 * reach;
            let y = at.y + pose.look.1 * reach;
            // The lid: the eye gets flat and a little wider; a sleeping eye ends as an arc.
            let arc = pose.asleep && pose.lid == LID_STEPS;
            let squash = if arc { (1.0, 1.0) } else { (1.0 + 0.25 * shut, 1.0 - 0.85 * shut) };
            let place = Matrix3x2 { m11: squash.0 * size.0, m12: 0.0, m21: 0.0, m22: squash.1 * size.1, m31: x, m32: y };
            // Worn moods stay through a blink (the lid flattens them), not in sleep.
            let open = !pose.asleep;
            let wink = open && pose.wear.mood == 1 && side < 0.0;
            // The sleeping arc turned over: a closed, glad eye.
            let place = if wink { Matrix3x2 { m22: -place.m22, ..place } } else { place };
            // SAFETY: as in `draw_static`.
            unsafe {
                rt.SetTransform(&(place * base));
                if arc || wink {
                    rt.FillGeometry(&s.arc, &b.bead, None);
                } else if open && pose.wear.mood == 2 {
                    rt.FillEllipse(&ellipse(0.0, 0.0, 5.0, 6.5), &b.bead);
                    rt.FillEllipse(&ellipse(0.0, 0.0, 5.0, 6.5), &b.eye_glow);
                    rt.FillGeometry(&s.star, &b.glint, None);
                } else {
                    let eye = ellipse(0.0, 0.0, 5.0, 6.5);
                    rt.FillEllipse(&eye, &b.bead);
                    rt.FillEllipse(&eye, &b.eye_glow);
                    // Glints: radii 21% x 16% at (41%, 28%) and 9% x 6.5% at (73%, 75.5%) of the 10x13 box.
                    rt.FillEllipse(&ellipse(-0.9, -2.86, 2.1, 2.08), &b.glint);
                    rt.FillEllipse(&ellipse(2.3, 3.315, 0.9, 0.845), &b.glint_small);
                }
            }
        }
    }
}

fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE { point: pt(x, y), radiusX: rx, radiusY: ry }
}
