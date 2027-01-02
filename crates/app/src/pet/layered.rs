//! Direct2D software rendering into a 32-bit premultiplied DIB, shown with UpdateLayeredWindowIndirect.
//! No GPU device. At rest size the static picture is kept, and an eye move redraws only a small dirty rectangle.
//! From mimi-rust/src/present/layered.rs.

use super::bars::{self, Heights};
use super::draw::{Painter, Pose, eye_box, place};
use super::strip;
use crate::theme::Theme;
use crate::win::Layout;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::*;

use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UPDATELAYEREDWINDOWINFO, UpdateLayeredWindowIndirect};
use windows::core::{Interface, Result};
use windows_numerics::Matrix3x2;

/// The surface of the pet window at one pixel size.
pub struct Surface {
    painter: Painter,
    rt: ID2D1RenderTarget,
    dc_rt: ID2D1DCRenderTarget,
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    layout: Layout,
    /// The DIB pixels, `w * h * 4` bytes, top-down.
    bits: *mut u8,
    /// The static picture and the pose (eyes ignored) it shows.
    kept: Vec<u8>,
    kept_for: Option<Pose>,
    last: Option<Pose>,
    /// The level bars of the music strip. They are not in the kept picture.
    bars: Heights,
    factory: ID2D1Factory,
    theme: &'static Theme,
}

impl Surface {
    pub fn new(factory: &ID2D1Factory, hwnd: HWND, layout: Layout, theme: &'static Theme) -> Result<Self> {
        let (w, h) = (layout.w, layout.h);
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0 * layout.scale,
            dpiY: 96.0 * layout.scale,
            ..Default::default()
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: a memory DC with its own DIB section; Drop frees both.
        unsafe {
            // What can fail comes before the GDI objects: no Surface, no Drop to free them.
            let dc_rt = factory.CreateDCRenderTarget(&props)?;
            let rt: ID2D1RenderTarget = dc_rt.cast()?;
            let painter = Painter::new(factory, &rt, layout.canvas_w, layout.scale, theme)?;
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).inspect_err(|_| {
                let _ = DeleteDC(dc);
            })?;
            let old = SelectObject(dc, bitmap.into());
            Ok(Self { painter, rt, dc_rt, hwnd, dc, bitmap, old, layout, bits: bits.cast(), kept: Vec::new(), kept_for: None, last: None, bars: bars::STILL, factory: factory.clone(), theme })
        }
    }

    /// New colours: the kept picture is dropped, the next present draws everything.
    pub fn set_theme(&mut self, theme: &'static Theme) -> Result<()> {
        (self.kept_for, self.last, self.theme) = (None, None, theme);
        self.painter.set_theme(&self.rt, theme)
    }

    /// The pixels as they are on screen: premultiplied BGRA, top-down, `w * h * 4` bytes.
    pub fn pixels(&self) -> (&[u8], i32, i32) {
        // SAFETY: GDI is done with the bits, and `bits` is the whole DIB, alive as long as `self`.
        unsafe {
            let _ = GdiFlush();
            (std::slice::from_raw_parts(self.bits, (self.layout.w * self.layout.h * 4) as usize), self.layout.w, self.layout.h)
        }
    }

    fn whole(&self) -> RECT {
        RECT { left: 0, top: 0, right: self.layout.w, bottom: self.layout.h }
    }

    /// Every pixel the eyes can reach, in any state.
    fn eye_area(&self, pose: Pose) -> RECT {
        let at = place(pose.body, pose.face, pose.perch);
        let (s, mid) = (self.layout.scale, self.layout.canvas_w / 2.0 + at.x);
        let (half_w, top, bottom) = eye_box(at);
        RECT {
            left: (((mid - half_w) * s).floor() as i32).max(0),
            top: (top * s).floor() as i32,
            right: (((mid + half_w) * s).ceil() as i32).min(self.layout.w),
            bottom: ((bottom * s).ceil() as i32).min(self.layout.h),
        }
    }

    fn paint(&self, area: &RECT, draw: impl FnOnce() -> Result<()>) -> Result<()> {
        // SAFETY: the DC holds the DIB; BeginDraw and EndDraw pair.
        unsafe {
            self.dc_rt.BindDC(self.dc, area)?;
            self.rt.BeginDraw();
            let drawn = draw();
            self.rt.EndDraw(None, None)?;
            drawn
        }
    }

    fn update(&self, dirty: &RECT) -> Result<()> {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let (at, from) = (POINT { x: self.layout.x, y: self.layout.y }, POINT::default());
        let size = SIZE { cx: self.layout.w, cy: self.layout.h };
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            pptDst: &at,
            psize: &size,
            hdcSrc: self.dc,
            pptSrc: &from,
            crKey: COLORREF(0),
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: dirty,
            ..Default::default()
        };
        // SAFETY: every pointer in `info` lives for the call.
        unsafe { UpdateLayeredWindowIndirect(self.hwnd, &info).ok() }
    }

    fn redraw(&mut self, pose: Pose) -> Result<()> {
        self.paint(&self.whole(), || {
            self.painter.draw(&self.rt, pose)?;
            self.draw_bars(pose, Matrix3x2::identity());
            Ok(())
        })?;
        self.kept_for = None;
        self.last = Some(pose);
        // The position, size and pixels of the window change in one call.
        self.update(&self.whole())
    }

    fn draw_bars(&self, pose: Pose, shift: Matrix3x2) {
        if pose.strip == 0 {
            return;
        }
        // SAFETY: between BeginDraw and EndDraw (the callers are inside `paint`).
        unsafe { self.rt.SetTransform(&(Matrix3x2::translation((self.layout.canvas_w - strip::W) / 2.0, 0.0) * shift)) };
        strip::draw_bars(&self.rt, &self.factory, self.theme, strip::alpha(pose.body.0, pose.body.1, pose.face), self.bars, pose.tint.bars);
    }

    /// The level bars moved: their rectangle alone is drawn again and shown.
    pub fn bars(&mut self, heights: Heights) -> Result<()> {
        if std::mem::replace(&mut self.bars, heights) == heights {
            return Ok(());
        }
        let Some(pose) = self.last.filter(|p| p.strip != 0) else { return Ok(()) };
        // No kept picture (the last frame was drawn whole): make one.
        if self.kept_for.is_none() {
            return self.present(pose);
        }
        let (x, y, w, h) = strip::BARS_AREA;
        let area = self.device((x + (self.layout.canvas_w - strip::W) / 2.0, y, w, h));
        self.copy(&area, false);
        let shift = Matrix3x2::translation(-area.left as f32 / self.layout.scale, -area.top as f32 / self.layout.scale);
        self.paint(&area, || {
            self.draw_bars(pose, shift);
            Ok(())
        })?;
        self.update(&area)
    }

    /// A rectangle of logical px as device px, inside the window. It starts on a multiple of 4 logical px: a whole
    /// pixel at every usual Windows scale, so that text lands exactly where the whole drawing put it.
    fn device(&self, (x, y, w, h): (f32, f32, f32, f32)) -> RECT {
        let s = self.layout.scale;
        let start = |v: f32| (((v / 4.0).floor() * 4.0 * s).round() as i32).max(0);
        RECT { left: start(x), top: start(y), right: (((x + w) * s).ceil() as i32).min(self.layout.w), bottom: (((y + h) * s).ceil() as i32).min(self.layout.h) }
    }

    /// The pixels of `area` from one buffer to the other.
    fn copy(&mut self, area: &RECT, keep: bool) {
        let row = self.layout.w as usize * 4;
        let (from, to) = (area.left as usize * 4, area.right as usize * 4);
        for y in area.top as usize..area.bottom as usize {
            let span = y * row + from..y * row + to;
            // SAFETY: inside the DIB, which has the size of `kept`.
            unsafe {
                if keep {
                    std::ptr::copy_nonoverlapping(self.bits.add(span.start), self.kept[span.clone()].as_mut_ptr(), span.len());
                } else {
                    std::ptr::copy_nonoverlapping(self.kept[span.clone()].as_ptr(), self.bits.add(span.start), span.len());
                }
            }
        }
    }

    /// A strip at rest whose countdown or round line moved on: only those pixels are drawn again, into the kept
    /// picture too. The whole body takes about five times as long, once a second.
    fn tick(&mut self, pose: Pose) -> Result<()> {
        let key = Pose { look: (0.0, 0.0), lid: 0, asleep: false, ..pose };
        let Some(old) = self.kept_for.filter(|old| *old != key) else { return Ok(()) };
        if pose.strip == 0 || old.strip == 0 || (Pose { strip: key.strip, line: key.line, ..old }) != key || strip::alpha(pose.body.0, pose.body.1, pose.face) < 1.0 {
            return Ok(());
        }
        let line = match (old.line, key.line) {
            (a, b) if a == b => None,
            (Some(a), Some(b)) if b > a => Some((a, b)),
            _ => return Ok(()),
        };
        let digits = if old.strip == key.strip { None } else { strip::tick_area(old.strip) };
        if old.strip != key.strip && digits.is_none() {
            return Ok(());
        }
        let canvas = self.layout.canvas_w;
        let areas = [
            digits.map(|(x, y, w, h)| self.device((x + (canvas - strip::W) / 2.0, y, w, h))),
            line.map(|(a, b)| {
                let s = self.layout.scale;
                self.device(((canvas - pose.body.0) / 2.0 + f32::from(a) / s - 1.0, pose.body.1 - 3.0, f32::from(b - a) / s + 2.0, 3.0))
            }),
        ];
        for (i, area) in areas.into_iter().enumerate() {
            let Some(area) = area else { continue };
            let shift = Matrix3x2::translation(-area.left as f32 / self.layout.scale, -area.top as f32 / self.layout.scale);
            // What is on screen may hold eyes elsewhere; here it is the kept picture.
            self.paint(&area, || {
                self.painter.draw_tick(&self.rt, pose, i == 0, line.filter(|_| i == 1), shift);
                Ok(())
            })?;
            // SAFETY: GDI is done with the bits.
            unsafe {
                let _ = GdiFlush();
            }
            self.copy(&area, true);
            self.update(&area)?;
        }
        // A fault in the digits: draw it all again, without the strip.
        self.kept_for = (!strip::broken()).then_some(key);
        Ok(())
    }

    pub fn present(&mut self, pose: Pose) -> Result<()> {
        // A squish, a growing panel or a sliding face changes the static picture every frame: draw it all.
        // A moving hat reaches outside the area of the eyes, also on its last step.
        if pose.squish != (1.0, 1.0) || self.last.is_some_and(|l| l.body != pose.body || l.hat != pose.hat || l.perch != pose.perch) {
            return self.redraw(pose);
        }
        self.tick(pose)?;
        let key = Pose { look: (0.0, 0.0), lid: 0, asleep: false, ..pose };
        // A tick and nothing else: the eyes are as they were.
        if self.kept_for == Some(key) && self.last.is_some_and(|l| (l.look, l.lid, l.asleep) == (pose.look, pose.lid, pose.asleep) && l != pose) {
            self.last = Some(pose);
            return Ok(());
        }
        self.last = Some(pose);
        let mut dirty = self.eye_area(pose);
        let whole = self.kept_for != Some(key);
        if whole {
            dirty = self.whole();
            self.paint(&dirty, || self.painter.draw_static(&self.rt, pose))?;
            // SAFETY: GDI is done with the bits, and `bits` is the whole DIB.
            unsafe {
                let _ = GdiFlush();
                self.kept = std::slice::from_raw_parts(self.bits, (self.layout.w * self.layout.h * 4) as usize).to_vec();
            }
            self.kept_for = Some(key);
        } else {
            self.copy(&dirty, false);
        }
        // A target bound to a part of the DC starts at that part's corner.
        let shift = Matrix3x2::translation(-dirty.left as f32 / self.layout.scale, -dirty.top as f32 / self.layout.scale);
        self.paint(&dirty, || {
            self.painter.draw_top(&self.rt, pose, shift);
            // The eyes never reach the bars: they are drawn with a new kept picture only.
            if whole {
                self.draw_bars(pose, shift);
            }
            Ok(())
        })?;
        self.update(&dirty)
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: the objects made in `new`, released once.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Threading::{GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources};

    /// The quick path of a countdown must leave the very picture that drawing all of it gives.
    #[test]
    fn a_countdown_tick_draws_the_same_picture_as_a_whole_redraw() {
        use crate::strip::View;
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_LAYERED, WS_POPUP};
        // SAFETY: a factory used by this thread only, and a layered window that is never shown.
        let factory: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }.unwrap();
        let window = unsafe { CreateWindowExW(WS_EX_LAYERED, windows::core::w!("STATIC"), windows::core::w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None) }.unwrap();
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let layout = Layout { x: 0, y: 0, w: (374.0 * scale) as i32, h: (60.0 * scale) as i32, scale, canvas_w: 374.0 };
            let surface = || Surface::new(&factory, window, layout, &crate::theme::THEMES[0]).unwrap();
            let view = |left: &str| strip::set(&Some(View::Timer { title: "Focus", of: "of 25:00".into(), left: left.into() }), 0);
            let pose = |revision, line| Pose {
                look: (0.0, 0.0),
                lid: 0,
                asleep: false,
                squish: (1.0, 1.0),
                body: (324.0, 44.0, 22.0),
                face: 0.0,
                wear: Default::default(),
                hat: (0, 0.0, 1.0),
                line: Some(line),
                strip: revision,
                perch: Default::default(),
                tint: Default::default(),
            };
            let mut ticked = surface();
            ticked.present(pose(view("24:38"), 10)).unwrap();
            let last = pose(view("24:37"), 14);
            assert!(strip::tick_area(last.strip - 1).is_some(), "the quick path is taken");
            ticked.present(last).unwrap();
            let mut whole = surface();
            whole.present(last).unwrap();
            let differ = ticked.pixels().0.iter().zip(whole.pixels().0).filter(|(a, b)| a != b).count();
            let w = layout.w as usize;
            let at: Vec<_> = ticked.pixels().0.iter().zip(whole.pixels().0).enumerate().filter(|(_, (a, b))| a != b).map(|(i, (a, b))| (i / 4 % w, i / 4 / w, i32::from(*a) - i32::from(*b))).collect();
            let far = at.iter().map(|p| p.2.abs()).max();
            let bounds = (at.iter().map(|p| p.0).min(), at.iter().map(|p| p.0).max(), at.iter().map(|p| p.1).min(), at.iter().map(|p| p.1).max(), far);
            assert_eq!(differ, 0, "at scale {scale}: {bounds:?}");
        }
        // SAFETY: the window made above.
        unsafe { DestroyWindow(window) }.unwrap();
    }

    /// The bars' own rectangle, and an eye move after it, must give the very picture of a whole drawing.
    #[test]
    fn moved_bars_draw_the_same_picture_as_a_whole_redraw() {
        use crate::strip::View;
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_LAYERED, WS_POPUP};
        // SAFETY: a factory used by this thread only, and a layered window that is never shown.
        let factory: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }.unwrap();
        let window = unsafe { CreateWindowExW(WS_EX_LAYERED, windows::core::w!("STATIC"), windows::core::w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None) }.unwrap();
        let revision = strip::set(&Some(View::Music { title: "Paper Lanterns".into(), cover: None }), 0);
        let pose = |look| Pose {
            look,
            lid: 0,
            asleep: false,
            squish: (1.0, 1.0),
            body: (strip::MUSIC_W, 32.0, 16.0),
            face: 0.0,
            wear: Default::default(),
            hat: (0, 0.0, 1.0),
            line: None,
            strip: revision,
            perch: Default::default(),
            tint: Default::default(),
        };
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let layout = Layout { x: 0, y: 0, w: (374.0 * scale) as i32, h: (60.0 * scale) as i32, scale, canvas_w: 374.0 };
            let surface = || Surface::new(&factory, window, layout, &crate::theme::THEMES[0]).unwrap();
            let mut moved = surface();
            moved.present(pose((0.0, 0.0))).unwrap();
            let before = moved.pixels().0.to_vec();
            // Up, then down: what a high bar leaves behind must go.
            for heights in [[36; 5], [6, 20, 9, 31, 12]] {
                moved.bars(heights).unwrap();
                let mut whole = surface();
                whole.bars(heights).unwrap();
                whole.present(pose((0.0, 0.0))).unwrap();
                assert!(moved.pixels().0 == whole.pixels().0, "bars at scale {scale}: {heights:?}");
            }
            assert!(moved.pixels().0 != before, "the bars are on the picture");
            moved.present(pose((3.0, 1.0))).unwrap();
            // Against the same eye move on a surface whose bars never moved.
            let mut still = surface();
            still.bars([6, 20, 9, 31, 12]).unwrap();
            still.present(pose((0.0, 0.0))).unwrap();
            still.present(pose((3.0, 1.0))).unwrap();
            assert!(moved.pixels().0 == still.pixels().0, "eyes at scale {scale}");
        }
        assert!(!strip::broken());
        // SAFETY: the window made above.
        unsafe { DestroyWindow(window) }.unwrap();
    }

    /// A face that went from seat to seat leaves no trace of itself or its pill, and an eye move there covers it.
    #[test]
    fn a_moved_face_draws_the_same_picture_as_a_whole_redraw() {
        use crate::motion::{Perch, Seat};
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_LAYERED, WS_POPUP};
        // SAFETY: a factory used by this thread only, and a layered window that is never shown.
        let factory: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }.unwrap();
        let window = unsafe { CreateWindowExW(WS_EX_LAYERED, windows::core::w!("STATIC"), windows::core::w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None) }.unwrap();
        let seat = |x| Perch { seat: Seat { x, y: 27.5, left: -29.0, top: -15.5, w: 120.0, h: 32.0 }, on: 1.0 };
        let pose = |perch, look| Pose {
            look,
            lid: 0,
            asleep: false,
            squish: (1.0, 1.0),
            body: (470.0, 224.0, 32.0),
            face: 1.0,
            wear: Default::default(),
            hat: (0, 0.0, 1.0),
            line: None,
            strip: 0,
            perch,
            tint: Default::default(),
        };
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let layout = Layout { x: 0, y: 0, w: (520.0 * scale) as i32, h: (257.0 * scale) as i32, scale, canvas_w: 520.0 };
            let surface = || Surface::new(&factory, window, layout, &crate::theme::THEMES[0]).unwrap();
            let mut moved = surface();
            // The middle, the first seat, an eye move there, then a far seat.
            let steps = [(Perch::default(), (0.0, 0.0)), (seat(-190.0), (0.0, 0.0)), (seat(-190.0), (3.0, 2.0)), (seat(110.0), (3.0, 2.0)), (seat(110.0), (-3.0, -2.0))];
            let mut before = Vec::new();
            for (perch, look) in steps {
                moved.present(pose(perch, look)).unwrap();
                let mut whole = surface();
                whole.present(pose(perch, look)).unwrap();
                assert!(moved.pixels().0 == whole.pixels().0, "at scale {scale}: {perch:?} {look:?}");
                assert!(moved.pixels().0 != before, "the picture changed");
                before = moved.pixels().0.to_vec();
            }
        }
        // SAFETY: the window made above.
        unsafe { DestroyWindow(window) }.unwrap();
    }

    #[test]
    fn the_tint_is_baked_once_stays_off_a_ring_and_the_shoulders_lie_outside_the_body() {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_LAYERED, WS_POPUP};
        // SAFETY: a factory used by this thread only, and a layered window that is never shown.
        let factory: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }.unwrap();
        let window = unsafe { CreateWindowExW(WS_EX_LAYERED, windows::core::w!("STATIC"), windows::core::w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None) }.unwrap();
        let theme = &crate::theme::THEMES[0];
        let layout = Layout { x: 0, y: 0, w: 520, h: 257, scale: 1.0, canvas_w: 520.0 };
        let pose = |h, off| Pose {
            look: (0.0, 0.0),
            lid: 0,
            asleep: false,
            squish: (1.0, 1.0),
            body: (400.0, h, 16.0),
            face: 0.0,
            wear: Default::default(),
            hat: (0, 0.0, 1.0),
            line: None,
            strip: 0,
            perch: Default::default(),
            tint: crate::pet::tint::Tint { off, ..Default::default() },
        };
        // (red, green, blue, alpha) of a pixel.
        let at = |s: &Surface, x: usize, y: usize| {
            let p = &s.pixels().0[(y * 520 + x) * 4..][..4];
            [p[2], p[1], p[0], p[3]]
        };
        let mut surface = Surface::new(&factory, window, layout, theme).unwrap();
        surface.present(pose(100.0, false)).unwrap();
        let (left, right) = (at(&surface, 64, 50), at(&surface, 450, 50));
        assert!(left[1] > right[1] + 20, "the colour comes from the left: {left:?} {right:?}");
        // The body spans 60..460: a shoulder lies just outside, in the colour of the edge beside it, and not lower.
        let shoulder = at(&surface, 59, 0);
        assert!(shoulder[3] > 200 && shoulder[1].abs_diff(at(&surface, 61, 0)[1]) <= 3, "{shoulder:?}");
        assert!(at(&surface, 460, 0)[3] > 200 && at(&surface, 53, 0)[3] < 40 && at(&surface, 55, 5)[3] < 40);
        let baked = crate::pet::tint::bakes();
        surface.present(pose(101.0, false)).unwrap();
        let mut second = Surface::new(&factory, window, layout, theme).unwrap();
        second.present(pose(90.0, false)).unwrap();
        assert_eq!(crate::pet::tint::bakes(), baked, "nothing changed");
        surface.present(pose(100.0, true)).unwrap();
        let (left, right) = (at(&surface, 64, 50), at(&surface, 450, 50));
        assert!(left[1].abs_diff(right[1]) <= 6, "no tint while ringing: {left:?} {right:?}");
        // The tucked line has no shoulders.
        surface.present(pose(7.0, false)).unwrap();
        assert!(at(&surface, 58, 0)[3] < 40);
        // SAFETY: the window made above.
        unsafe { DestroyWindow(window) }.unwrap();
    }

    #[test]
    fn a_surface_that_cannot_be_made_leaves_no_gdi_object() {
        // SAFETY: a factory used by this thread only; the count of this process's GDI objects.
        let factory: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }.unwrap();
        // SAFETY: the handle of this process needs no close.
        let count = || unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) };
        // 40,000 x 40,000 px of 4 bytes: no DIB of that size.
        let layout = Layout { x: 0, y: 0, w: 40_000, h: 40_000, scale: 1.0, canvas_w: 470.0 };
        let make = || Surface::new(&factory, HWND::default(), layout, &crate::theme::THEMES[0]);
        assert!(make().is_err());
        let before = count();
        for _ in 0..200 {
            assert!(make().is_err());
        }
        // Other tests of this process may hold a few objects for a moment.
        assert!(count() < before + 100, "{before} -> {}", count());
    }
}
