//! The magnifier of the colour picker: a small clay card beside the cursor with the pixels around it, the colour and
//! the keys. A click-through layered window that exists only while a pick runs, drawn with Direct2D as the pet is. It
//! never lies over the pixels that the pick reads.

use crate::log::note;
use crate::theme::Theme;
use mimi_shell::pick::{CELLS, Look};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, PCWSTR, Result, w};
use windows_numerics::Vector2;

const CLASS: PCWSTR = w!("MimiNativeDevLoupe");
/// Logical px of the window: the card and the room for its lip and shadow.
const W: f32 = 212.0;
const H: f32 = 180.0;
const CARD: (f32, f32, f32, f32) = (6.0, 4.0, 206.0, 170.0);
const CELL: f32 = 9.0;
/// From the cursor to the window. The read square reaches 5 px from the cursor.
const GAP: f32 = 18.0;
/// Nunito is Mimi's font with all three alphabets.
const FONTS: [&[u8]; 2] = [include_bytes!("../assets/Nunito-700.ttf"), include_bytes!("../assets/Nunito-800.ttf")];

/// Where the window of this size goes: right of and below the cursor; on the other side where the monitor ends.
/// Physical px; a monitor left of or above the primary one has negative ones.
fn beside((cx, cy): (i32, i32), monitor: (i32, i32, i32, i32), (w, h): (i32, i32), gap: i32) -> (i32, i32) {
    let (left, top, right, bottom) = monitor;
    let side = |c: i32, size: i32, from: i32, to: i32| {
        let after = c + gap;
        if after + size <= to { after } else { (c - gap - size).max(from) }
    };
    (side(cx, w, left, right), side(cy, h, top, bottom))
}

/// The monitor of a point: its rectangle and scale.
fn monitor((x, y): (i32, i32)) -> ((i32, i32, i32, i32), f32) {
    // SAFETY: plain queries with valid out-structures.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let r = info.rcMonitor;
        ((r.left, r.top, r.right, r.bottom), dpi as f32 / 96.0)
    }
}

/// The two text sizes, with Nunito from the program's own bytes.
struct Text {
    factory: IDWriteFactory5,
    loader: IDWriteInMemoryFontFileLoader,
    hex: IDWriteTextFormat,
    hint: IDWriteTextFormat,
}

impl Text {
    fn new() -> Result<Self> {
        // SAFETY: the font bytes are static; the loader is unregistered in Drop.
        unsafe {
            let factory: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let loader = factory.CreateInMemoryFontFileLoader()?;
            factory.RegisterFontFileLoader(&loader)?;
            let made = (|| {
                let builder: IDWriteFontSetBuilder1 = factory.CreateFontSetBuilder()?.cast()?;
                for font in FONTS {
                    let file = loader.CreateInMemoryFontFileReference(&factory, font.as_ptr().cast(), font.len() as u32, None)?;
                    builder.AddFontFile(&file)?;
                }
                let fonts = factory.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?;
                let format = |weight, size| -> Result<IDWriteTextFormat> {
                    let f = factory.CreateTextFormat(w!("Nunito"), &fonts, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
                    f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    Ok(f)
                };
                Ok((format(DWRITE_FONT_WEIGHT_EXTRA_BOLD, 16.0)?, format(DWRITE_FONT_WEIGHT_BOLD, 11.0)?))
            })();
            match made {
                Ok((hex, hint)) => Ok(Self { factory, loader, hex, hint }),
                Err(e) => {
                    let _ = factory.UnregisterFontFileLoader(&loader);
                    Err(e)
                }
            }
        }
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: registered in `new`, unregistered once.
        let _ = unsafe { self.factory.UnregisterFontFileLoader(&self.loader) };
    }
}

fn rgb(argb: u32) -> D2D1_COLOR_F {
    let c = |shift: u32| f32::from((argb >> shift) as u8) / 255.0;
    D2D1_COLOR_F { r: c(16), g: c(8), b: c(0), a: c(24) }
}

fn rounded(left: f32, top: f32, right: f32, bottom: f32, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: square(left, top, right, bottom), radiusX: r, radiusY: r }
}

fn square(left: f32, top: f32, right: f32, bottom: f32) -> windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
    windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F { left, top, right, bottom }
}

/// The picture at one scale: a DIB, its render target and the fonts.
struct Canvas {
    text: Text,
    rt: ID2D1DCRenderTarget,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    /// The DIB pixels, for the tests' pictures.
    #[cfg(test)]
    bits: *const u8,
    size: (i32, i32),
    scale: f32,
}

impl Canvas {
    fn new(scale: f32) -> Result<Self> {
        let size = ((W * scale).ceil() as i32, (H * scale).ceil() as i32);
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0 * scale,
            dpiY: 96.0 * scale,
            ..Default::default()
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: a factory of this thread and a memory DC with its own DIB section; Drop frees the GDI objects. What
        // can fail comes before them.
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let rt = factory.CreateDCRenderTarget(&props)?;
            let text = Text::new()?;
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).inspect_err(|_| {
                let _ = DeleteDC(dc);
            })?;
            let old = SelectObject(dc, bitmap.into());
            Ok(Self {
                text,
                rt,
                dc,
                bitmap,
                old,
                #[cfg(test)]
                bits: bits.cast(),
                size,
                scale,
            })
        }
    }

    fn draw(&self, look: &Look, theme: &Theme, hint: &str) -> Result<()> {
        let area = RECT { left: 0, top: 0, right: self.size.0, bottom: self.size.1 };
        let (l, t, r, b) = CARD;
        let mid = (l + r) / 2.0;
        // SAFETY: the DC holds the DIB; BeginDraw and EndDraw pair; every resource belongs to this target.
        unsafe {
            self.rt.BindDC(self.dc, &area)?;
            let brush = self.rt.CreateSolidColorBrush(&rgb(theme.clay), None)?;
            let paint = |argb: u32| brush.SetColor(&rgb(argb));
            self.rt.BeginDraw();
            self.rt.Clear(None);
            // The soft shadow and the lip of Mimi's clay.
            for d in 1..5 {
                let d = d as f32;
                paint(0x0E00_0000);
                self.rt.FillRoundedRectangle(&rounded(l - d, t - d + 4.0, r + d, b + d + 3.0, 18.0 + d), &brush);
            }
            paint(theme.lip);
            self.rt.FillRoundedRectangle(&rounded(l, t + 3.0, r, b + 3.0, 18.0), &brush);
            paint(theme.clay);
            self.rt.FillRoundedRectangle(&rounded(l, t, r, b, 18.0), &brush);
            paint(if theme.light { 0x90FF_FFFF } else { 0x1CFF_FFFF });
            self.rt.DrawRoundedRectangle(&rounded(l + 1.0, t + 1.0, r - 1.0, b - 1.0, 17.0), &brush, 1.0, None);
            // The pixels, in a groove.
            let side = CELLS as f32 * CELL;
            let (gx, gy) = (mid - side / 2.0, t + 12.0);
            paint(theme.lip);
            self.rt.FillRoundedRectangle(&rounded(gx - 4.0, gy - 4.0, gx + side + 4.0, gy + side + 4.0, 8.0), &brush);
            self.rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            for (i, cell) in look.cells.iter().take(CELLS * CELLS).enumerate() {
                let (x, y) = (gx + (i % CELLS) as f32 * CELL, gy + (i / CELLS) as f32 * CELL);
                paint(0xFF00_0000 | cell);
                self.rt.FillRectangle(&square(x, y, x + CELL, y + CELL), &brush);
            }
            self.rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            // The picked one: a white ring in a dark one, to be seen on any colour.
            let at = |d: f32| {
                let n = (CELLS / 2) as f32 * CELL;
                rounded(gx + n - d, gy + n - d, gx + n + CELL + d, gy + n + CELL + d, 2.0 + d)
            };
            paint(0xC000_0000);
            self.rt.DrawRoundedRectangle(&at(2.0), &brush, 1.5, None);
            paint(0xFFFF_FFFF);
            self.rt.DrawRoundedRectangle(&at(0.75), &brush, 1.5, None);
            // The swatch and the hex, together in the middle.
            let hex: Vec<u16> = look.hex().encode_utf16().collect();
            let row = gy + side + 10.0;
            let layout = self.text.factory.CreateTextLayout(&hex, &self.text.hex, 160.0, 22.0)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            let from = mid - (16.0 + 8.0 + m.width) / 2.0;
            if let Some(cell) = look.cells.get(CELLS * CELLS / 2) {
                paint(0xFF00_0000 | cell);
                let dot = D2D1_ELLIPSE { point: Vector2 { x: from + 8.0, y: row + 11.0 }, radiusX: 8.0, radiusY: 8.0 };
                self.rt.FillEllipse(&dot, &brush);
                paint(theme.txt & 0x00FF_FFFF | 0x6000_0000);
                self.rt.DrawEllipse(&dot, &brush, 1.0, None);
            }
            paint(theme.txt);
            self.rt.DrawTextLayout(Vector2 { x: from + 24.0, y: row }, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            let hint: Vec<u16> = hint.encode_utf16().collect();
            let layout = self.text.factory.CreateTextLayout(&hint, &self.text.hint, r - l, 18.0)?;
            layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            paint(theme.dim);
            self.rt.DrawTextLayout(Vector2 { x: l, y: row + 24.0 }, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            self.rt.EndDraw(None, None)
        }
    }

    /// The pixels as drawn: premultiplied BGRA, top-down.
    #[cfg(test)]
    fn pixels(&self) -> &[u8] {
        // SAFETY: GDI is done with the bits after the flush, and `bits` is the whole DIB.
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, (self.size.0 * self.size.1 * 4) as usize)
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: the objects made in `new`, released once.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: windows::Win32::Foundation::WPARAM, lparam: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
    // SAFETY: the arguments that Windows gave us.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

pub struct Loupe {
    hwnd: HWND,
    canvas: Option<Canvas>,
    /// What the window shows.
    shown: Option<(Vec<u32>, &'static str)>,
}

impl Loupe {
    pub fn new() -> Result<Self> {
        // SAFETY: plain class and window creation on this thread; a second registration of the class only fails.
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, lpszClassName: CLASS, ..Default::default() };
            RegisterClassW(&class);
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(ex, CLASS, w!("Mimi native dev magnifier"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)?;
            // Out of captures, so that a read after a fast move does not get the magnifier's own pixels.
            let set = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            let mut now = 0;
            let _ = GetWindowDisplayAffinity(hwnd, &mut now);
            note!("magnifier capture exclusion set={} affinity={now:#x}", set.is_ok());
            Ok(Self { hwnd, canvas: None, shown: None })
        }
    }

    /// Draws what changed and moves beside the cursor.
    pub fn show(&mut self, look: &Look, theme: &'static Theme, hint: &'static str) -> Result<()> {
        let (area, scale) = monitor(look.at);
        if self.canvas.as_ref().is_none_or(|c| c.scale != scale) {
            (self.canvas, self.shown) = (Some(Canvas::new(scale)?), None);
        }
        let Some(canvas) = &self.canvas else { return Ok(()) };
        if self.shown.as_ref().is_none_or(|(cells, words)| *cells != look.cells || *words != hint) {
            canvas.draw(look, theme, hint)?;
            self.shown = Some((look.cells.clone(), hint));
        }
        let (mut x, y) = beside(look.at, area, canvas.size, (GAP * scale).round() as i32);
        if crate::win::OFF_SCREEN.load(std::sync::atomic::Ordering::Relaxed) {
            x += 20_000;
        }
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let (at, from) = (POINT { x, y }, POINT::default());
        let size = SIZE { cx: canvas.size.0, cy: canvas.size.1 };
        // SAFETY: every pointer lives for the call; the window is ours.
        unsafe {
            UpdateLayeredWindow(self.hwnd, None, Some(&at), Some(&size), Some(canvas.dc), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA)?;
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }
}

impl Drop for Loupe {
    fn drop(&mut self) {
        // SAFETY: our own window, on its thread.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_magnifier_stays_on_its_monitor_and_off_the_read_pixels() {
        let left = (-2560, -200, 0, 1240);
        for scale in [1.0_f32, 1.25, 1.5, 2.0, 3.0] {
            let size = ((W * scale).ceil() as i32, (H * scale).ceil() as i32);
            let gap = (GAP * scale).round() as i32;
            for monitor in [(0, 0, 1920, 1080), left, (1920, 0, 5760, 2160)] {
                let (l, t, r, b) = monitor;
                for at in [(l, t), (r - 1, t), (l, b - 1), (r - 1, b - 1), ((l + r) / 2, (t + b) / 2)] {
                    let (x, y) = beside(at, monitor, size, gap);
                    assert!(x >= l && y >= t && x + size.0 <= r && y + size.1 <= b, "{scale} {monitor:?} {at:?} {x},{y}");
                    let half = CELLS as i32 / 2;
                    let apart = x > at.0 + half || x + size.0 <= at.0 - half || y > at.1 + half || y + size.1 <= at.1 - half;
                    assert!(apart, "{scale} {monitor:?} {at:?} {x},{y}");
                }
            }
        }
        assert_eq!(beside((10, 10), (0, 0, 1920, 1080), (212, 180), 18), (28, 28));
        assert_eq!(beside((-5, 1230), left, (212, 180), 18), (-235, 1032));
    }

    /// MIMI_LOUPE_SHOTS=<folder>: writes the magnifier in three themes and languages, on flat grey.
    #[test]
    fn the_magnifier_draws_in_every_theme_and_language() {
        let out = std::env::var_os("MIMI_LOUPE_SHOTS").map(std::path::PathBuf::from);
        let look = Look { at: (0, 0), cells: crate::picker::test_cells() };
        for id in ["cocoa", "amber", "white"] {
            for (lang, hint) in ["en", "ru", "az"].into_iter().zip(crate::picker::HINT) {
                for scale in [1.0_f32, 1.5] {
                    let canvas = Canvas::new(scale).unwrap();
                    canvas.draw(&look, &crate::theme::THEMES[crate::theme::index(id)], hint).unwrap();
                    let px = canvas.pixels();
                    let at = |x: f32, y: f32| {
                        let i = ((y * scale) as usize * canvas.size.0 as usize + (x * scale) as usize) * 4;
                        [px[i + 2], px[i + 1], px[i], px[i + 3]]
                    };
                    let mid = (CARD.0 + CARD.2) / 2.0;
                    assert_eq!(at(mid, CARD.1 + 12.0 + 49.5), [0xFF, 0x8A, 0x65, 0xFF], "the middle cell shows the pixel as it is");
                    assert_eq!(at(1.0, 1.0)[3], 0, "the corner is clear");
                    if let Some(dir) = &out {
                        let flat: Vec<u8> = px
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .flat_map(|p| {
                                let under = |c: u8| c.saturating_add((0x80 * u16::from(255 - p[3]) / 255) as u8);
                                [under(p[2]), under(p[1]), under(p[0]), 255]
                            })
                            .collect();
                        image::save_buffer(dir.join(format!("loupe-{id}-{lang}-{}.png", (scale * 100.0) as u32)), &flat, canvas.size.0 as u32, canvas.size.1 as u32, image::ExtendedColorType::Rgba8)
                            .unwrap();
                    }
                }
            }
        }
    }
}
