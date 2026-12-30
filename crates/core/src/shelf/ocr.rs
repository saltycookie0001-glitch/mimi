//! "Copy text" for a shelf picture: Windows' built-in offline OCR (Windows.Media.Ocr), no network.
//! The text goes only to the clipboard; it is never stored or logged.

use serde::Serialize;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::HSTRING;

#[derive(Serialize)]
pub struct OcrOut {
    chars: usize,
    lines: usize,
    lang: String,
}

/// RGBA to BGRA (the order SoftwareBitmap wants).
fn to_bgra(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect()
}

/// Size that fits the engine's limit, keeping the shape. None = no change needed.
fn fit(w: u32, h: u32, max: u32) -> Option<(u32, u32)> {
    if w <= max && h <= max {
        return None;
    }
    let k = f64::from(max) / f64::from(w.max(h));
    Some((((f64::from(w) * k) as u32).max(1), ((f64::from(h) * k) as u32).max(1)))
}

fn join_lines<S: AsRef<str>>(lines: &[S]) -> String {
    lines.iter().map(|l| l.as_ref().trim_end()).collect::<Vec<_>>().join("\r\n").trim().to_string()
}

fn engine() -> Result<OcrEngine, String> {
    if hook!("MIMI_OCR_FORCE_NONE").is_some_and(|v| v == "1") {
        return Err("no-language".into()); // test hook
    }
    OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| OcrEngine::TryCreateFromLanguage(&Language::CreateLanguage(&HSTRING::from("en-US"))?)).map_err(|_| "no-language".to_string())
}

fn read(engine: &OcrEngine, img: &image::RgbaImage) -> Result<(String, usize), String> {
    let e = |e: windows::core::Error| e.to_string();
    let stream = InMemoryRandomAccessStream::new().map_err(e)?;
    let w = DataWriter::CreateDataWriter(&stream).map_err(e)?;
    w.WriteBytes(&to_bgra(img.as_raw())).map_err(e)?;
    let buf = w.DetachBuffer().map_err(e)?;
    let bmp = SoftwareBitmap::CreateCopyFromBuffer(&buf, BitmapPixelFormat::Bgra8, img.width() as i32, img.height() as i32).map_err(e)?;
    let result = engine.RecognizeAsync(&bmp).map_err(e)?.join().map_err(e)?;
    let lines: Vec<String> = result.Lines().map_err(e)?.into_iter().filter_map(|l| l.Text().ok()).map(|t| t.to_string_lossy()).collect();
    Ok((join_lines(&lines), lines.len()))
}

fn recognize(path: &std::path::Path) -> Result<(String, usize, String), String> {
    // SAFETY: first WinRT call on this worker thread; "already initialised" is fine.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let engine = engine()?;
    let lang = engine.RecognizerLanguage().and_then(|l| l.LanguageTag()).map(|t| t.to_string_lossy()).unwrap_or_default();
    let mut img = image::open(path).map_err(|e| e.to_string())?.to_rgba8();
    let max = OcrEngine::MaxImageDimension().unwrap_or(2600);
    if let Some((w, h)) = fit(img.width(), img.height(), max) {
        img = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
    }
    let (mut text, mut n) = read(&engine, &img)?;
    // ponytail: tiny text reads badly; one retry at 2x when nothing came back. Upgrade: pick the scale by text height.
    if text.is_empty() && img.height() < 1000 && img.width() * 2 <= max && img.height() * 2 <= max {
        let big = image::imageops::resize(&img, img.width() * 2, img.height() * 2, image::imageops::FilterType::Triangle);
        (text, n) = read(&engine, &big)?;
    }
    Ok((text, n, lang))
}

/// Reads the text in a picture: the text, its lines and the language. The clipboard is not touched.
pub async fn shelf_ocr_read(id: String) -> Result<(String, usize, String), String> {
    let (_, path) = super::picture(&id)?;
    crate::async_runtime::spawn_blocking(move || recognize(&path)).await.map_err(|e| e.to_string())?
}

/// Reads the text in a picture and copies it. chars = 0 means no text was found (clipboard untouched).
pub async fn shelf_ocr(id: String) -> Result<OcrOut, String> {
    let (text, lines, lang) = shelf_ocr_read(id).await?;
    let chars = text.chars().count();
    if chars > 0 {
        super::clip::clipboard_write(text)?;
    }
    Ok(OcrOut { chars, lines, lang })
}

/// Opens Windows language settings (to add a language that has text reading).
pub fn shelf_ocr_fix() -> Result<(), String> {
    std::process::Command::new("explorer.exe").arg("ms-settings:regionlanguage").spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_swaps_red_and_blue() {
        assert_eq!(to_bgra(&[1, 2, 3, 4, 5, 6, 7, 8]), vec![3, 2, 1, 4, 7, 6, 5, 8]);
    }

    #[test]
    fn fit_keeps_shape() {
        assert_eq!(fit(100, 50, 200), None);
        assert_eq!(fit(4000, 2000, 2000), Some((2000, 1000)));
        assert_eq!(fit(1000, 5000, 2500), Some((500, 2500)));
    }

    #[test]
    fn lines_join_in_order() {
        assert_eq!(join_lines(&["Hello ", "Mimi"]), "Hello\r\nMimi");
        assert_eq!(join_lines::<&str>(&[]), "");
    }
}
