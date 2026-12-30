//! Direct2D software rendering into a 32-bit premultiplied DIB, shown with UpdateLayeredWindowIndirect.
//! No GPU device. At rest size the static picture is kept, and an eye move redraws only a small dirty rectangle.
//! From mimi-rust/src/present/layered.rs.

use super::draw::{Painter, Pose, eye_box, lift};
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
            Ok(Self { painter, rt, dc_rt, hwnd, dc, bitmap, old, layout, bits: bits.cast(), kept: Vec::new(), kept_for: None, last: None })
        }
    }

    /// New colours: the kept picture is dropped, the next present draws everything.
    pub fn set_theme(&mut self, theme: &'static Theme) -> Result<()> {
        (self.kept_for, self.last) = (None, None);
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
    fn eye_area(&self, face: f32, down: f32) -> RECT {
        let (s, mid) = (self.layout.scale, self.layout.canvas_w / 2.0);
        let (half_w, top, bottom) = eye_box(face);
        let (top, bottom) = (top + down, bottom + down);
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
        self.paint(&self.whole(), || self.painter.draw(&self.rt, pose))?;
        self.kept_for = None;
        self.last = Some(pose);
        // The position, size and pixels of the window change in one call.
        self.update(&self.whole())
    }

    pub fn present(&mut self, pose: Pose) -> Result<()> {
        // A squish or a growing panel changes the static picture every frame: draw it all.
        // A moving hat reaches outside the area of the eyes, also on its last step.
        if pose.squish != (1.0, 1.0) || self.last.is_some_and(|l| l.body != pose.body || l.hat != pose.hat) {
            return self.redraw(pose);
        }
        self.last = Some(pose);
        let key = Pose { look: (0.0, 0.0), lid: 0, asleep: false, ..pose };
        let mut dirty = self.eye_area(pose.face, lift(pose.body.1, pose.face));
        if self.kept_for != Some(key) {
            dirty = self.whole();
            self.paint(&dirty, || self.painter.draw_static(&self.rt, pose))?;
            // SAFETY: GDI is done with the bits, and `bits` is the whole DIB.
            unsafe {
                let _ = GdiFlush();
                self.kept = std::slice::from_raw_parts(self.bits, (self.layout.w * self.layout.h * 4) as usize).to_vec();
            }
            self.kept_for = Some(key);
        } else {
            let row = self.layout.w as usize * 4;
            let (from, to) = (dirty.left as usize * 4, dirty.right as usize * 4);
            for y in dirty.top as usize..dirty.bottom as usize {
                let span = y * row + from..y * row + to;
                // SAFETY: inside the DIB, which has the size of `kept`.
                unsafe { std::ptr::copy_nonoverlapping(self.kept[span.clone()].as_ptr(), self.bits.add(span.start), span.len()) };
            }
        }
        // A target bound to a part of the DC starts at that part's corner.
        let shift = Matrix3x2::translation(-dirty.left as f32 / self.layout.scale, -dirty.top as f32 / self.layout.scale);
        self.paint(&dirty, || {
            self.painter.draw_top(&self.rt, pose, shift);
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
