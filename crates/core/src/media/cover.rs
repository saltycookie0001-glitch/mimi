//! Cover pictures for the panels: bytes from the media session or from Spotify, cropped square, made small and
//! with round corners (the software renderer cannot clip a picture to a round shape).

use image::{ImageReader, Limits, imageops::FilterType};
use std::io::Cursor;
use std::time::Duration;

/// Largest file that is read, and largest side that is decoded.
const MAX_BYTES: usize = 4_000_000;
const MAX_SIDE: u32 = 4096;

/// The bytes of a "data:image/..;base64," address.
pub fn data_url_bytes(url: &str) -> Option<Vec<u8>> {
    let (head, data) = url.strip_prefix("data:image/")?.split_once(',')?;
    if !head.ends_with(";base64") || data.len() / 4 * 3 > MAX_BYTES {
        return None;
    }
    let mut out = Vec::with_capacity(data.len() / 4 * 3);
    let (mut bits, mut n) = (0u32, 0);
    for c in data.bytes().take_while(|c| *c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(v);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    Some(out)
}

/// A square of `side` px as straight-alpha RGBA, the corners cut with `radius` px. None: not a picture, or too large.
pub fn square(bytes: &[u8], side: u32, radius: u32) -> Option<Vec<u8>> {
    square_within(bytes, side, radius, (MAX_BYTES, MAX_SIDE, 64 << 20))
}

/// `square` with other limits: the file's bytes, its largest side and the decoder's memory.
pub fn square_within(bytes: &[u8], side: u32, radius: u32, (max_bytes, max_side, max_alloc): (usize, u32, u64)) -> Option<Vec<u8>> {
    if bytes.len() > max_bytes || side == 0 {
        return None;
    }
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(max_side);
    limits.max_image_height = Some(max_side);
    limits.max_alloc = Some(max_alloc);
    reader.limits(limits);
    let mut out = reader.decode().ok()?.resize_to_fill(side, side, FilterType::Triangle).into_rgba8().into_raw();
    round(&mut out, side, radius.min(side / 2));
    Some(out)
}

/// Multiplies the alpha of the four corners by the cover of a circle (one pixel of smoothing).
fn round(rgba: &mut [u8], side: u32, r: u32) {
    for y in 0..r {
        for x in 0..r {
            let (dx, dy) = ((r - x) as f32 - 0.5, (r - y) as f32 - 0.5);
            let part = (r as f32 - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            for (px, py) in [(x, y), (side - 1 - x, y), (x, side - 1 - y), (side - 1 - x, side - 1 - y)] {
                let a = &mut rgba[((py * side + px) * 4 + 3) as usize];
                *a = (f32::from(*a) * part).round() as u8;
            }
        }
    }
}

/// Downloads a picture from a Spotify API reply: https only, at most 4 MB.
pub async fn fetch(url: &str) -> Option<Vec<u8>> {
    if !url.starts_with("https://") {
        return None;
    }
    let http = reqwest::Client::builder().timeout(Duration::from_secs(8)).build().ok()?;
    let mut reply = http.get(url).send().await.ok()?.error_for_status().ok()?;
    let mut out = Vec::new();
    while let Some(chunk) = reply.chunk().await.ok()? {
        if out.len() + chunk.len() > MAX_BYTES {
            return None;
        }
        out.extend_from_slice(&chunk);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_data_url_gives_its_bytes_back() {
        for plain in [&b"M"[..], b"Ma", b"Man", b"\x00\xff\x10 cover"] {
            let url = format!("data:image/png;base64,{}", crate::media::base64(plain));
            assert_eq!(data_url_bytes(&url).as_deref(), Some(plain));
        }
        for bad in ["", "data:text/html;base64,TWFu", "data:image/png,TWFu", "data:image/png;base64,@@@@", "https://x/y.png"] {
            assert_eq!(data_url_bytes(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_picture_becomes_a_small_square_with_round_corners() {
        let mut png = Vec::new();
        image::RgbImage::from_pixel(300, 200, image::Rgb([200, 40, 40])).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let out = square(&png, 64, 16).unwrap();
        assert_eq!(out.len(), 64 * 64 * 4);
        assert_eq!(out[3], 0, "the corner is cut");
        assert_eq!(&out[(32 * 64 + 32) * 4..][..4], [200, 40, 40, 255]);
        assert_eq!(square(b"not a picture", 64, 16), None);
    }
}
