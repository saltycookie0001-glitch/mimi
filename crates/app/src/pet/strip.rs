//! The words, chips and bar of a strip on the pet's body (mimi-1.2 strip.css). Logical px of a 324 x 44 body.
//! A fault here (an error or a panic) turns the strips off and nothing else: a ring must never wait for a strip.

use super::bars::Heights;
use super::shapes::{pt, rect};
use crate::font::Fonts;
use crate::strip::{COVER_PX, View, widest_left};
use crate::theme::Theme;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{Result, w};
use windows_numerics::Vector2;

/// The body of a strip.
pub const W: f32 = 324.0;
/// The body of the music strip (board C).
pub const MUSIC_W: f32 = 236.0;
/// Its parts, from the left edge of that body: the cover and its side, the title's fixed slot, the first bar.
const COVER: (f32, f32, f32) = (66.0, 5.0, 22.0);
const TITLE_X: f32 = 96.0;
const TITLE_W: f32 = 96.0;
const BARS_X: f32 = 200.0;
/// All that the five level bars can reach, on the 324 px body (x, y, w, h).
pub const BARS_AREA: (f32, f32, f32, f32) = ((W - MUSIC_W) / 2.0 + BARS_X, 7.0, 23.0, 18.0);
/// The text column: from, width (the face plate starts at 131).
const TEXT_X: f32 = 12.0;
const TEXT_W: f32 = 111.0;
/// Where the right slot ends.
const RIGHT: f32 = 316.0;

#[derive(Default)]
struct Shown {
    view: Option<View>,
    lang: usize,
    revision: u32,
    /// The revision that this one differs from in the digits of the LED window only; 0: none.
    ticked_from: u32,
    /// The words before these were of the music strip: the face may still be on its way from the left.
    was_music: bool,
}

/// Only the time left of the same round changed, and the window keeps its size.
fn is_tick(old: &Option<View>, new: &Option<View>) -> bool {
    matches!((old, new), (Some(View::Timer { title: a, of: b, left: c }), Some(View::Timer { title, of, left })) if a == title && b == of && c.len() == left.len())
}

thread_local! {
    static SHOWN: RefCell<Shown> = RefCell::default();
    static TEXT: RefCell<Option<Text>> = const { RefCell::new(None) };
    static BROKEN: Cell<bool> = const { Cell::new(false) };
    /// Where the LED window of the last whole drawing is: (x, width).
    static LED: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
}

/// Takes what to show and gives its revision; 0: no strip.
pub fn set(view: &Option<View>, lang: usize) -> u32 {
    SHOWN.with_borrow_mut(|s| {
        if s.view != *view || s.lang != lang {
            s.ticked_from = if s.lang == lang && is_tick(&s.view, view) { s.revision } else { 0 };
            s.was_music = matches!(s.view, Some(View::Music { .. }));
            (s.view, s.lang) = (view.clone(), lang);
            s.revision = s.revision.wrapping_add(1).max(1);
        }
        if s.view.is_some() { s.revision.max(1) } else { 0 }
    })
}

/// The part of the body (x, y, w, h) that differs from the picture of revision `from`, when only the digits do.
pub fn tick_area(from: u32) -> Option<(f32, f32, f32, f32)> {
    let (x, w) = LED.get()?;
    SHOWN.with_borrow(|s| (from != 0 && s.ticked_from == from && !broken()).then_some((x + 2.0, 9.0, w - 4.0, 26.0)))
}

/// True after a fault.
pub fn broken() -> bool {
    BROKEN.get()
}

/// No mood lamp on the volume strip (its bar says it) and on the music strip (it would underline the title).
pub fn no_lamp() -> bool {
    SHOWN.with_borrow(|s| matches!(s.view, Some(View::Volume { .. } | View::Music { .. })))
}

/// True while the music strip shows, and until other words follow the next ones: the face then sits at the left of
/// a wide, low body.
pub fn face_left() -> bool {
    SHOWN.with_borrow(|s| s.was_music || matches!(s.view, Some(View::Music { .. })))
}

/// How much of the words shows over a body of this size: none before it is wide, none as a panel grows.
pub fn alpha(w: f32, h: f32, face: f32) -> f32 {
    let part = |v: f32| v.clamp(0.0, 1.0);
    let full = SHOWN.with_borrow(|s| if matches!(s.view, Some(View::Music { .. })) { MUSIC_W } else { W });
    // Nothing before the body covers the outermost word (8 px in from each side): no clip is needed.
    part((w - (full - 16.0)) / 16.0) * part(1.0 - 4.0 * face) * part((70.0 - h) / 26.0)
}

/// Runs strip work; false (and no more strips) when it failed or panicked.
pub fn guarded(work: impl FnOnce() -> Result<()>) -> bool {
    let done = matches!(catch_unwind(AssertUnwindSafe(work)), Ok(Ok(())));
    if !done {
        fault();
    }
    done
}

fn fault() {
    BROKEN.set(true);
    crate::log::keep!("strip fault: strips are off");
}

/// A frame that could not be shown also on a new surface: with a strip on it, the strip is the suspect (EndDraw
/// reports its errors only there).
pub fn lost(strip: u32, again: Result<()>) {
    if strip != 0 && again.is_err() {
        fault();
        // The loop takes one more turn, which puts the body back.
        let _ = slint::invoke_from_event_loop(|| {});
    }
}

/// Another try after a fault: the fonts and the places are made anew.
pub fn mend() {
    BROKEN.set(false);
    TEXT.set(None);
    LED.set(None);
}

/// Everything of the strip but the face. The transform of `rt` is at the body's left top corner. No layer and no clip
/// is pushed: a fault leaves the target as it was.
pub fn draw(rt: &ID2D1RenderTarget, factory: &ID2D1Factory, theme: &Theme, alpha: f32) {
    paint(rt, factory, theme, alpha, Part::Words);
}

/// The digits of the LED window alone, over a picture that `draw` made (`tick_area`).
pub fn draw_tick(rt: &ID2D1RenderTarget, factory: &ID2D1Factory, theme: &Theme) {
    paint(rt, factory, theme, 1.0, Part::Tick);
}

/// The level bars of the music strip, over a picture that `draw` made (`BARS_AREA`). Other strips have none.
pub fn draw_bars(rt: &ID2D1RenderTarget, factory: &ID2D1Factory, theme: &Theme, alpha: f32, heights: Heights, colour: Option<u32>) {
    paint(rt, factory, theme, alpha, Part::Bars(heights, colour.unwrap_or(theme.am)));
}

enum Part {
    /// All but the level bars.
    Words,
    Tick,
    Bars(Heights, u32),
}

fn paint(rt: &ID2D1RenderTarget, factory: &ID2D1Factory, theme: &Theme, alpha: f32, part: Part) {
    if broken() || alpha <= 0.0 {
        return;
    }
    let drawn = guarded(|| {
        // Debug builds only: a made-up fault, to prove that a ring does not care.
        #[cfg(debug_assertions)]
        assert!(std::env::var_os("MIMI_STRIP_FAULT").is_none(), "made-up strip fault");
        SHOWN.with_borrow(|s| {
            let Some(view) = &s.view else { return Ok(()) };
            TEXT.with_borrow_mut(|text| {
                let text = match text {
                    Some(t) => t,
                    None => text.insert(Text::new()?),
                };
                let paint = Paint { rt, factory, theme, text, lang: s.lang, alpha };
                match (view, &part) {
                    (View::Timer { left, .. }, Part::Tick) => paint.led(left, true),
                    (View::Music { .. }, Part::Bars(heights, colour)) => paint.bars(*heights, *colour),
                    (_, Part::Bars(..)) => Ok(()),
                    _ => paint.view(view),
                }
            })
        })
    });
    if !drawn {
        // The loop takes one more turn, which puts the body back.
        let _ = slint::invoke_from_event_loop(|| {});
    }
}

/// Figtree (Nunito for Russian, as the panels do) and the dotted digits of Doto.
struct Text {
    fonts: Fonts,
    led: IDWriteTextFormat,
}

impl Text {
    fn new() -> Result<Self> {
        let fonts = Fonts::new(&[
            include_bytes!("../../assets/Figtree-600.ttf"),
            include_bytes!("../../assets/Figtree-700.ttf"),
            include_bytes!("../../assets/Nunito-600.ttf"),
            include_bytes!("../../assets/Nunito-700.ttf"),
            include_bytes!("../../assets/Doto-900.ttf"),
        ])?;
        let led = fonts.format(w!("Doto"), DWRITE_FONT_WEIGHT_BLACK, 30.0)?;
        Ok(Self { fonts, led })
    }

    fn layout(&self, text: &str, lang: usize, bold: bool, size: f32, width: f32, height: f32) -> Result<IDWriteTextLayout> {
        let family = if lang == 1 { w!("Nunito") } else { w!("Figtree") };
        let weight = if bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_SEMI_BOLD };
        self.make(&self.fonts.format(family, weight, size)?, text, width, height)
    }

    /// A song's title in its slot: one line with "..." where it does not fit. Nunito has the Cyrillic letters.
    fn title(&self, title: &str) -> Result<IDWriteTextLayout> {
        let cyrillic = title.chars().any(|c| ('\u{400}'..='\u{52f}').contains(&c));
        let layout = self.layout(title, usize::from(cyrillic), true, 13.0, TITLE_W, 18.0)?;
        // SAFETY: a live layout and its factory.
        unsafe {
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let dots = self.fonts.factory.CreateEllipsisTrimmingSign(&layout)?;
            layout.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
        }
        Ok(layout)
    }

    fn make(&self, format: &IDWriteTextFormat, text: &str, width: f32, height: f32) -> Result<IDWriteTextLayout> {
        let text: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: a new layout of a live format.
        unsafe { self.fonts.factory.CreateTextLayout(&text, format, width, height) }
    }
}

fn width_of(layout: &IDWriteTextLayout) -> Result<f32> {
    let mut m = DWRITE_TEXT_METRICS::default();
    // SAFETY: a live layout and a valid out-structure.
    unsafe { layout.GetMetrics(&mut m)? };
    Ok(m.width)
}

fn color(argb: u32) -> D2D1_COLOR_F {
    let c = |shift: u32| f32::from((argb >> shift) as u8) / 255.0;
    D2D1_COLOR_F { r: c(16), g: c(8), b: c(0), a: c(24) }
}

fn round(x: f32, y: f32, w: f32, h: f32, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: rect(x, y, w, h), radiusX: r, radiusY: r }
}

struct Paint<'a> {
    rt: &'a ID2D1RenderTarget,
    factory: &'a ID2D1Factory,
    theme: &'a Theme,
    text: &'a Text,
    lang: usize,
    alpha: f32,
}

impl Paint<'_> {
    fn brush(&self, argb: u32) -> Result<ID2D1SolidColorBrush> {
        // SAFETY: a brush of this target.
        unsafe {
            let brush = self.rt.CreateSolidColorBrush(&color(argb), None)?;
            brush.SetOpacity(self.alpha);
            Ok(brush)
        }
    }

    fn fill(&self, shape: D2D1_ROUNDED_RECT, argb: u32) -> Result<()> {
        let brush = self.brush(argb)?;
        // SAFETY: between BeginDraw and EndDraw of `rt`, as every call below.
        unsafe { self.rt.FillRoundedRectangle(&shape, &brush) };
        Ok(())
    }

    fn put(&self, layout: &IDWriteTextLayout, x: f32, y: f32, argb: u32) -> Result<()> {
        let brush = self.brush(argb)?;
        // SAFETY: as above.
        unsafe { self.rt.DrawTextLayout(Vector2 { x, y }, layout, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP) };
        Ok(())
    }

    /// One line of the text column, with "..." where it does not fit.
    fn line(&self, text: &str, bold: bool, (y, h): (f32, f32), argb: u32) -> Result<()> {
        let layout = self.text.layout(text, self.lang, bold, 12.0, TEXT_W, h)?;
        // SAFETY: a live layout and its factory.
        unsafe {
            let dots = self.text.fonts.factory.CreateEllipsisTrimmingSign(&layout)?;
            layout.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
        }
        self.put(&layout, TEXT_X, y, argb)
    }

    fn view(&self, view: &View) -> Result<()> {
        let t = self.theme;
        match view {
            View::Alarm { label, clock, left } => {
                self.line(label, true, (6.0, 16.0), t.txt)?;
                self.line(clock, false, (22.0, 15.0), t.am)?;
                self.chip(left)
            }
            View::Timer { title, of, left } => {
                self.line(title, true, (6.0, 16.0), t.txt)?;
                self.line(of, false, (22.0, 15.0), t.dim)?;
                self.led(left, false)
            }
            View::Volume { percent } => self.volume(*percent),
            View::Music { title, cover } => self.music(title, cover.as_deref()),
        }
    }

    /// The countdown to an alarm: an amber word on a clay chip, as wide as its widest word in this language.
    fn chip(&self, left: &str) -> Result<()> {
        let layout = |s: &str| self.text.layout(s, self.lang, true, 12.0, 100.0, 24.0);
        let mut w = width_of(&layout(left)?)?;
        for s in widest_left(self.lang) {
            w = w.max(width_of(&layout(&s)?)?);
        }
        let w = w.ceil() + 20.0;
        let x = RIGHT - w;
        self.fill(round(x, 12.0, w, 24.0, 12.0), self.theme.lip)?;
        self.fill(round(x, 10.0, w, 24.0, 12.0), self.theme.clay)?;
        let word = layout(left)?;
        let at = x + (w - width_of(&word)?) / 2.0;
        self.put(&word, at, 10.0, self.theme.am)
    }

    /// The time left in an LED window: Doto digits and two round dots (Doto's own colon is a cross).
    fn led(&self, left: &str, tick: bool) -> Result<()> {
        const COLON: f32 = 6.0;
        let digits = |s: &str| self.text.make(&self.text.led, s, 200.0, 30.0);
        let (minutes, seconds) = left.split_once(':').unwrap_or((left, "00"));
        let pair = width_of(&digits("00")?)?;
        let first = digits(minutes)?;
        // A round of 100 minutes or more needs a third digit.
        let front = width_of(&first)?.max(pair);
        let w = front + COLON + pair + 8.0;
        let x = RIGHT - w;
        LED.set(Some((x, w)));
        // A tick wipes the inside only: the round corners of the window stay as they are.
        let window = if tick { round(x + 2.0, 9.0, w - 4.0, 26.0, 0.0) } else { round(x, 7.0, w, 30.0, 6.0) };
        self.fill(window, self.theme.win)?;
        self.put(&first, x + 4.0 + front - width_of(&first)?, 7.0, self.theme.led)?;
        let colon = x + 4.0 + front + COLON / 2.0;
        for y in [19.0, 25.0] {
            self.fill(round(colon - 1.3, y - 1.3, 2.6, 2.6, 1.3), self.theme.led)?;
        }
        self.put(&digits(seconds)?, x + 4.0 + front + COLON, 7.0, self.theme.led)
    }

    /// The cover and the title of the 236 px body, which lies in the middle of the 324 px one.
    fn music(&self, title: &str, cover: Option<&[u8]>) -> Result<()> {
        let left = (W - MUSIC_W) / 2.0;
        let (x, y, side) = (left + COVER.0, COVER.1, COVER.2);
        match cover {
            Some(pixels) => {
                let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
                let size = D2D_SIZE_U { width: COVER_PX, height: COVER_PX };
                if pixels.len() == (COVER_PX * COVER_PX * 4) as usize {
                    // SAFETY: the pixels are as long as the size says; drawn between BeginDraw and EndDraw.
                    unsafe {
                        let bitmap = self.rt.CreateBitmap(size, Some(pixels.as_ptr().cast()), COVER_PX * 4, &props)?;
                        self.rt.DrawBitmap(&bitmap, Some(&rect(x, y, side, side)), self.alpha, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                    }
                }
            }
            None => {
                self.fill(round(x, y, side, side, 6.0), self.theme.clay)?;
                self.note(x, y)?;
            }
        }
        let layout = self.text.title(title)?;
        self.put(&layout, left + TITLE_X, 7.0, self.theme.txt)
    }

    /// Two joined notes on the square of a song with no cover, whose corner is at (x, y).
    fn note(&self, x: f32, y: f32) -> Result<()> {
        let ink = self.theme.am;
        let brush = self.brush(ink)?;
        for at in [8.0, 15.0] {
            self.fill(round(x + at - 3.0, y + 13.5, 5.0, 4.0, 2.0), ink)?;
            self.fill(round(x + at + 0.5, y + 5.0, 1.5, 10.5, 0.0), ink)?;
        }
        // SAFETY: between BeginDraw and EndDraw.
        unsafe { self.rt.FillRectangle(&rect(x + 8.5, y + 4.5, 8.5, 2.5), &brush) };
        Ok(())
    }

    fn bars(&self, heights: Heights, colour: u32) -> Result<()> {
        let (left, ..) = BARS_AREA;
        for (i, half) in heights.into_iter().enumerate() {
            let h = f32::from(half) / 2.0;
            self.fill(round(left + 5.0 * i as f32, 16.0 - h / 2.0, 3.0, h, 1.5), colour)?;
        }
        Ok(())
    }

    /// A speaker, a bar and the number.
    fn volume(&self, percent: u8) -> Result<()> {
        let t = self.theme;
        let brush = self.brush(t.am)?;
        // SAFETY: new geometries of this factory, drawn between BeginDraw and EndDraw.
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(pt(8.0, 19.0), D2D1_FIGURE_BEGIN_FILLED);
            for (x, y) in [(11.5, 19.0), (16.0, 15.0), (16.0, 29.0), (11.5, 25.0), (8.0, 25.0)] {
                sink.AddLine(pt(x, y));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            for (x, reach) in [(18.0, 3.5), (20.5, 6.0)] {
                sink.BeginFigure(pt(x, 22.0 - reach), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: pt(x + reach * 0.7, 22.0), point2: pt(x, 22.0 + reach) });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            self.rt.FillGeometry(&path, &brush, None);
            self.rt.DrawGeometry(&path, &brush, 1.4, None);
        }
        self.fill(round(32.0, 16.0, 91.0, 12.0, 6.0), t.groove)?;
        let fill = 87.0 * f32::from(percent.min(100)) / 100.0;
        if fill > 0.0 {
            self.fill(round(34.0, 18.0, fill, 8.0, 4.0f32.min(fill / 2.0)), t.am)?;
        }
        let number = self.text.layout(&percent.to_string(), self.lang, true, 14.0, 60.0, 24.0)?;
        let at = RIGHT - width_of(&number)?;
        self.put(&number, at, 10.0, t.txt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_frame_that_cannot_be_shown_is_a_fault_until_mended() {
        mend();
        lost(0, Err(windows::core::Error::empty()));
        lost(1, Ok(()));
        assert!(!broken());
        lost(1, Err(windows::Win32::Foundation::E_FAIL.into()));
        assert!(broken());
        mend();
        assert!(!broken());
    }

    #[test]
    fn a_fault_of_a_strip_is_caught_and_turns_strips_off() {
        assert!(guarded(|| Ok(())) && !broken());
        assert!(!guarded(|| panic!("test")));
        assert!(broken());
        BROKEN.set(false);
    }

    #[test]
    fn the_words_show_on_a_strip_only() {
        assert_eq!(alpha(W, 44.0, 0.0), 1.0);
        // The words start 8 px in from the sides: they never show over a body that does not reach them.
        for w in 0..=480 {
            let w = w as f32;
            assert!(alpha(w, 44.0, 0.0) == 0.0 || (W - w) / 2.0 < 8.0, "{w}");
        }
        // The closed pet, the tucked line, an open panel.
        assert_eq!((alpha(132.0, 40.0, 0.0), alpha(72.0, 7.0, 0.0), alpha(470.0, 224.0, 1.0)), (0.0, 0.0, 0.0));
    }

    #[test]
    fn a_long_title_is_cut_to_its_slot_on_one_line() {
        let text = Text::new().unwrap();
        for title in ["Paper Lanterns and a very long tail of words", "Очень длинное название песни о далёких огнях"] {
            let layout = text.title(title).unwrap();
            let mut m = DWRITE_TEXT_METRICS::default();
            let mut trim = DWRITE_TRIMMING::default();
            let mut sign = None;
            // SAFETY: a live layout and valid out-values.
            unsafe {
                layout.GetMetrics(&mut m).unwrap();
                layout.GetTrimming(&mut trim, &mut sign).unwrap();
            }
            assert!(m.lineCount == 1 && m.width <= TITLE_W && sign.is_some(), "{title}: {} {}", m.lineCount, m.width);
        }
        // The slot ends before the bars.
        const { assert!(TITLE_X + TITLE_W < BARS_X && BARS_X + 23.0 < MUSIC_W) };
    }

    #[test]
    fn a_change_of_words_is_a_new_revision() {
        let v = |p| Some(View::Volume { percent: p });
        let first = set(&v(1), 0);
        assert!(first > 0 && set(&v(1), 0) == first);
        assert!(set(&v(2), 0) != first);
        assert_eq!(set(&None, 0), 0);
    }
}
