//! Pictures in Rust (no ImageMagick): png, jpg, gif, webp (read only), bmp, tiff and ico to
//! png, jpg, gif, bmp, tiff, ico, avif and pdf. Same results as the old ImageMagick route:
//! first frame only, ico at most 256 px, jpg without alpha (flattened on white, quality 92).
//! Everything else (HEIC, SVG, AVIF input, webp output) still goes to ImageMagick (route.rs).
//! Call from a worker thread: it blocks.

use image::{
    DynamicImage, ExtendedColorType, ImageEncoder, ImageError, ImageReader, Limits, RgbImage,
    codecs::{avif::AvifEncoder, jpeg::JpegEncoder},
    imageops::FilterType,
};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref};
use std::io::{BufWriter, Write};
use std::path::Path;

/// Formats the crate reads (webp: lossy and lossless; gif, tiff, ico: the first picture).
const READ: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "ico"];
/// Formats it writes. webp stays on ImageMagick: the crate writes only lossless webp (big files).
const WRITE: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "ico", "avif", "pdf"];
const JPEG_QUALITY: u8 = 92; // ImageMagick's default
const MAX_SIDE: u32 = 16384; // decompression-bomb guard: no picture wider or taller, no more than 512 MB of pixels
const MAX_ALLOC: u64 = 512 << 20;
const ICO_SIDE: u32 = 256;
const AVIF_MAX_PIXELS: u64 = 12_000_000; // the pure-Rust AV1 encoder is slow and big in memory: larger ones go to ImageMagick
const PDF_MAX: f32 = 14400.0; // the largest page size (in points) PDF viewers accept

pub enum Fail {
    /// The crate could not handle this file: ImageMagick may (when it is installed). The text
    /// is the message for the user when it is not.
    Retry(String),
    /// Final: too big, or the output cannot be written.
    Stop(String),
}

/// True when this pair is done in Rust.
pub fn native(se: &str, de: &str) -> bool {
    READ.contains(&se) && WRITE.contains(&de)
}

fn decode(inp: &Path) -> Result<DynamicImage, Fail> {
    let retry = |e: &dyn ToString| Fail::Retry(format!("Cannot read this picture: {}", e.to_string()));
    let mut reader = ImageReader::open(inp).map_err(|e| retry(&e))?.with_guessed_format().map_err(|e| retry(&e))?;
    let mut limits = Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(MAX_SIDE), Some(MAX_SIDE), Some(MAX_ALLOC));
    reader.limits(limits);
    reader.decode().map_err(|e| match e {
        ImageError::Limits(_) => Fail::Stop("That picture is too big (over 16384 px a side or 512 MB).".into()),
        other => retry(&other),
    })
}

/// RGB with the transparent parts on white (JPEG and PDF have no alpha here).
fn flatten(img: &DynamicImage) -> RgbImage {
    let rgba = img.to_rgba8();
    let mut out = RgbImage::new(rgba.width(), rgba.height());
    for (o, p) in out.pixels_mut().zip(rgba.pixels()) {
        let a = u32::from(p[3]);
        o.0 = [0, 1, 2].map(|i| ((u32::from(p[i]) * a + 255 * (255 - a) + 127) / 255) as u8);
    }
    out
}

/// (bits, channels) from a JPEG's frame header (baseline, extended or progressive Huffman), or None.
fn jpeg_frame(b: &[u8]) -> Option<(u8, u8)> {
    if b.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut i = 2;
    while i + 4 <= b.len() {
        if b[i] != 0xFF {
            return None;
        }
        match b[i + 1] {
            0xFF => i += 1,               // fill byte
            0x01 | 0xD0..=0xD8 => i += 2, // markers with no length
            0xC0..=0xC2 => return Some((*b.get(i + 4)?, *b.get(i + 9)?)),
            0xD9 | 0xDA => return None,
            _ => i += 2 + usize::from(u16::from_be_bytes([b[i + 2], b[i + 3]])),
        }
    }
    None
}

/// The file's bytes when it really is a JPEG (by content, not by name) that a PDF can hold as it is.
fn jpeg_for_pdf(inp: &Path) -> Option<(Vec<u8>, u8)> {
    use std::io::Read;
    let mut f = std::fs::File::open(inp).ok()?;
    let mut b = vec![0u8; 2];
    f.read_exact(&mut b).ok()?;
    if b != [0xFF, 0xD8] {
        return None;
    }
    f.read_to_end(&mut b).ok()?;
    let (bits, channels) = jpeg_frame(&b)?;
    (bits == 8 && matches!(channels, 1 | 3)).then_some((b, channels))
}

fn pdf(img: &DynamicImage, inp: &Path) -> Result<Vec<u8>, String> {
    let (w, h) = (img.width(), img.height());
    // A JPEG with 1 or 3 channels goes into the PDF as it is (small, no new loss). Everything else
    // (CMYK, a PNG named .jpg, any other format) is flate-packed RGB.
    let (data, filter, gray) = if let Some((bytes, channels)) = jpeg_for_pdf(inp) {
        (bytes, Filter::DctDecode, channels == 1)
    } else {
        (miniz_oxide::deflate::compress_to_vec_zlib(flatten(img).as_raw(), 6), Filter::FlateDecode, false)
    };
    let (catalog, pages, page, content, im) = (Ref::new(1), Ref::new(2), Ref::new(3), Ref::new(4), Ref::new(5));
    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(pages);
    pdf.pages(pages).kids([page]).count(1);
    // One picture per page; the page has the picture's shape (1 pixel = 1 point, like ImageMagick).
    let k = (PDF_MAX / w.max(h) as f32).min(1.0);
    let (pw, ph) = (w as f32 * k, h as f32 * k);
    let mut p = pdf.page(page);
    p.parent(pages).media_box(Rect::new(0.0, 0.0, pw, ph)).contents(content);
    p.resources().x_objects().pair(Name(b"Im0"), im);
    p.finish();
    let mut c = Content::new();
    c.save_state().transform([pw, 0.0, 0.0, ph, 0.0, 0.0]).x_object(Name(b"Im0")).restore_state();
    pdf.stream(content, &c.finish());
    let mut x = pdf.image_xobject(im, &data);
    x.width(w as i32).height(h as i32).bits_per_component(8);
    if gray {
        x.color_space().device_gray()
    } else {
        x.color_space().device_rgb()
    }
    x.filter(filter);
    x.finish();
    Ok(pdf.finish())
}

fn encode(img: DynamicImage, inp: &Path, out: &Path, de: &str) -> Result<(), String> {
    let file = std::fs::File::create(out).map_err(|e| e.to_string())?;
    let mut w = BufWriter::new(file);
    let alpha = img.color().has_alpha();
    let err = |e: ImageError| e.to_string();
    match de {
        "pdf" => w.write_all(&pdf(&img, inp)?).map_err(|e| e.to_string())?,
        "jpg" | "jpeg" => JpegEncoder::new_with_quality(&mut w, JPEG_QUALITY).encode_image(&flatten(&img)).map_err(err)?,
        "ico" => {
            // Fits in 256 x 256 (one size, like ImageMagick's -resize "256x256>").
            let img = if img.width() > ICO_SIDE || img.height() > ICO_SIDE { img.resize(ICO_SIDE, ICO_SIDE, FilterType::Lanczos3) } else { img };
            DynamicImage::ImageRgba8(img.to_rgba8()).write_to(&mut w, image::ImageFormat::Ico).map_err(err)?
        }
        "gif" => DynamicImage::ImageRgba8(img.to_rgba8()).write_to(&mut w, image::ImageFormat::Gif).map_err(err)?,
        "png" => img.write_to(&mut w, image::ImageFormat::Png).map_err(err)?,
        "avif" => {
            // Speed 6 / quality 80: a few seconds for a photo, small file.
            let (rgba, (pw, ph)) = (img.to_rgba8(), (img.width(), img.height()));
            AvifEncoder::new_with_speed_quality(&mut w, 6, 80).write_image(rgba.as_raw(), pw, ph, ExtendedColorType::Rgba8).map_err(err)?
        }
        "bmp" | "tif" | "tiff" => {
            let eight = if alpha { DynamicImage::ImageRgba8(img.to_rgba8()) } else { DynamicImage::ImageRgb8(img.to_rgb8()) };
            eight.write_to(&mut w, if de == "bmp" { image::ImageFormat::Bmp } else { image::ImageFormat::Tiff }).map_err(err)?
        }
        _ => return Err(format!("Cannot write .{de}.")),
    }
    w.flush().map_err(|e| e.to_string())
}

/// A panic inside a decoder or encoder must not take Mimi down: it becomes a Retry (ImageMagick may cope).
fn guarded<T>(f: impl FnOnce() -> Result<T, Fail>) -> Result<T, Fail> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err(Fail::Retry("Mimi's picture reader failed on this file.".into())))
}

/// Converts one picture into OUT (the caller owns OUT and removes it on failure).
// ponytail: no timeout for the in-process codecs; the size limits above bound the work.
// Upgrade: run pictures in a child process that can be killed (like the other engines).
pub fn convert(inp: &Path, out: &Path) -> Result<(), Fail> {
    let img = guarded(|| decode(inp))?;
    let de = crate::convert::route::ext(out);
    if de == "avif" && u64::from(img.width()) * u64::from(img.height()) > AVIF_MAX_PIXELS {
        return Err(Fail::Retry("Too large for built-in AVIF: install ImageMagick, then try again.".into()));
    }
    guarded(|| encode(img, inp, out, &de).map_err(Fail::Stop))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("mimi-pics-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d.join(name)
    }
    fn go(inp: &Path, out: &Path) {
        assert!(convert(inp, out).is_ok());
    }

    #[test]
    fn png_to_jpg_flattens_alpha_on_white() {
        let (src, dst) = (tmp("a.png"), tmp("a.jpg"));
        RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0])).save(&src).unwrap(); // fully transparent
        go(&src, &dst);
        let px = image::open(&dst).unwrap().to_rgb8().get_pixel(8, 8).0;
        assert!(px.iter().all(|&c| c >= 250), "{px:?}");
        assert_eq!(&std::fs::read(&dst).unwrap()[..2], [0xFF, 0xD8]);
    }

    #[test]
    fn png_to_ico_fits_256() {
        let (src, dst) = (tmp("b.png"), tmp("b.ico"));
        RgbaImage::from_pixel(600, 300, Rgba([9, 9, 9, 255])).save(&src).unwrap();
        go(&src, &dst);
        let ico = image::open(&dst).unwrap();
        assert_eq!((ico.width(), ico.height()), (256, 128));
        let (src2, dst2) = (tmp("b2.png"), tmp("b2.ico"));
        RgbaImage::new(32, 32).save(&src2).unwrap();
        go(&src2, &dst2);
        assert_eq!(image::open(&dst2).unwrap().width(), 32); // small stays small
    }

    #[test]
    fn gif_to_png_takes_the_first_frame() {
        let (src, dst) = (tmp("c.gif"), tmp("c.png"));
        let frame = |c: [u8; 4]| image::Frame::new(RgbaImage::from_pixel(8, 8, Rgba(c)));
        let mut enc = image::codecs::gif::GifEncoder::new(std::fs::File::create(&src).unwrap());
        enc.encode_frames([frame([255, 0, 0, 255]), frame([0, 0, 255, 255])]).unwrap();
        drop(enc);
        go(&src, &dst);
        let px = image::open(&dst).unwrap().to_rgba8().get_pixel(4, 4).0;
        assert!(px[0] > 200 && px[2] < 50, "{px:?}"); // red, not blue
    }

    #[test]
    fn png_to_pdf_is_a_pdf_with_the_picture_size() {
        let (src, dst) = (tmp("d.png"), tmp("d.pdf"));
        RgbaImage::from_pixel(120, 80, Rgba([200, 10, 10, 255])).save(&src).unwrap();
        go(&src, &dst);
        let b = std::fs::read(&dst).unwrap();
        assert!(b.starts_with(b"%PDF-") && String::from_utf8_lossy(&b).trim_end().ends_with("%%EOF"));
        let text = String::from_utf8_lossy(&b);
        assert!(text.contains("/MediaBox [0 0 120 80]") && text.contains("/FlateDecode"), "{text}");
    }

    #[test]
    fn jpg_goes_into_the_pdf_unchanged() {
        let (src, dst) = (tmp("e.jpg"), tmp("e.pdf"));
        RgbImage::from_pixel(40, 40, image::Rgb([1, 2, 3])).save(&src).unwrap();
        go(&src, &dst);
        assert!(String::from_utf8_lossy(&std::fs::read(&dst).unwrap()).contains("/DCTDecode"));
    }

    #[test]
    fn png_named_jpg_is_not_passed_through_to_the_pdf() {
        let (png, fake, dst) = (tmp("h.png"), tmp("h.jpg"), tmp("h.pdf"));
        RgbaImage::from_pixel(30, 20, Rgba([5, 6, 7, 255])).save(&png).unwrap();
        std::fs::copy(&png, &fake).unwrap(); // PNG bytes, .jpg name
        go(&fake, &dst);
        let b = std::fs::read(&dst).unwrap();
        let text = String::from_utf8_lossy(&b);
        assert!(b.starts_with(b"%PDF-") && text.contains("/FlateDecode") && !text.contains("/DCTDecode"));
    }

    #[test]
    fn gray_jpg_is_passed_through_as_gray_and_cmyk_is_not() {
        let (src, dst) = (tmp("i.jpg"), tmp("i.pdf"));
        image::GrayImage::from_pixel(20, 20, image::Luma([90])).save(&src).unwrap();
        go(&src, &dst);
        let text = String::from_utf8_lossy(&std::fs::read(&dst).unwrap()).into_owned();
        assert!(text.contains("/DCTDecode") && text.contains("/DeviceGray"));
        // a 4-channel (CMYK) frame header is refused by jpeg_for_pdf's check
        let cmyk = [0xFF, 0xD8, 0xFF, 0xC0, 0, 17, 8, 0, 16, 0, 16, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(jpeg_frame(&cmyk), Some((8, 4)));
        assert_eq!(jpeg_frame(b"\x89PNG\r\n\x1a\n"), None);
    }

    #[test]
    fn a_codec_panic_becomes_an_error_not_a_crash() {
        let r: Result<(), Fail> = guarded(|| panic!("codec bug"));
        assert!(matches!(r, Err(Fail::Retry(_))));
    }

    #[test]
    fn heic_and_webp_output_stay_on_imagemagick() {
        use crate::convert::route::{Engine, choose};
        assert_eq!(choose("heic", "png", false), Ok(Engine::Imagemagick));
        assert!(!native("heic", "png") && !native("svg", "png") && !native("avif", "png"));
        assert!(!native("png", "webp") && native("png", "avif"));
        assert!(native("webp", "png") && native("png", "pdf") && native("tif", "jpg"));
    }

    #[test]
    fn png_to_avif_is_an_avif_file() {
        let (src, dst) = (tmp("g.png"), tmp("g.avif"));
        RgbaImage::from_pixel(64, 64, Rgba([10, 200, 30, 255])).save(&src).unwrap();
        go(&src, &dst);
        assert_eq!(&std::fs::read(&dst).unwrap()[4..12], b"ftypavif");
    }

    #[test]
    fn too_big_is_refused() {
        let src = tmp("f.png");
        RgbaImage::new(16385, 1).save(&src).unwrap();
        assert!(matches!(convert(&src, &tmp("f.jpg")), Err(Fail::Stop(_))));
    }

    /// Real conversions through run::convert with an empty PATH. pics.rs starts no program, so only Rust converts here.
    /// Run: cargo test --lib e2e_images -- --ignored --nocapture
    #[test]
    #[ignore]
    fn e2e_images() {
        let path = "";
        let dir = tmp("e2e");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("photo.png");
        RgbaImage::from_fn(640, 480, |x, y| Rgba([(x / 3) as u8, (y / 2) as u8, 128, if x < 100 { 40 } else { 255 }])).save(&src).unwrap();
        for to in ["jpg", "gif", "bmp", "tiff", "ico", "avif", "pdf", "png"] {
            let out = dir.join(format!("out.{to}"));
            let _ = std::fs::remove_file(&out);
            crate::convert::run::convert(&src, &out, path).unwrap_or_else(|e| panic!("png -> {to}: {e}"));
            println!("OK   png -> {to}: {} bytes", out.metadata().unwrap().len());
            let back = dir.join(format!("back-{to}.png"));
            if to != "pdf" {
                crate::convert::run::convert(&out, &back, path).unwrap_or_else(|e| panic!("{to} -> png: {e}"));
                println!("OK   {to} -> png: {} bytes", back.metadata().unwrap().len());
            }
        }
    }
}
