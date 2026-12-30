//! Test pictures from the app's own pixels (--dump-png), never from the screen: the pet's DIB and a software render of
//! the panel over it, on flat grey. A picture does not show what the desktop compositor does with the two windows.

use super::Island;
use crate::log::note;
use image::{Rgb, RgbImage};
use slint::ComponentHandle;
use std::path::PathBuf;

pub(super) struct Shots {
    dir: Option<PathBuf>,
    asked: Option<u32>,
    /// The frames of one size move, kept in memory until it ends.
    record: Option<(u32, Vec<RgbImage>)>,
}

impl Shots {
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir, asked: None, record: None }
    }

    pub fn ask(&mut self, n: u32) {
        self.asked = Some(n);
    }

    pub fn ask_move(&mut self, n: u32) {
        self.record = Some((n, Vec::new()));
    }

    fn save(&self, image: &RgbImage, name: String) {
        if let Some(dir) = &self.dir
            && let Err(e) = image.save(dir.join(&name))
        {
            note!("picture {name} failed: {e}");
        }
    }

    pub fn save_move(&mut self) {
        if let Some((n, frames)) = self.record.take_if(|r| !r.1.is_empty()) {
            for (i, image) in frames.iter().enumerate() {
                self.save(image, format!("m{n}_{i:03}.png"));
            }
            note!("pictures m{n} frames={}", frames.len());
        }
    }
}

impl Island {
    pub(super) fn record_frame(&mut self) {
        if self.shots.record.is_some() {
            let image = self.compose();
            if let Some((_, frames)) = &mut self.shots.record {
                frames.push(image);
            }
        }
    }

    /// Writes the picture that was asked for; call after the frame is drawn.
    pub(super) fn take_shot(&mut self) {
        if let Some(n) = self.shots.asked.take() {
            let image = self.compose();
            self.shots.save(&image, format!("d{n}.png"));
            note!("picture d{n}");
        }
    }

    fn compose(&self) -> RgbImage {
        // The pet's pixels are premultiplied, Slint's snapshot is not; `under` is what shows through.
        let over = |top: u8, under: u8, alpha: u8| top.saturating_add((u32::from(under) * u32::from(255 - alpha) / 255) as u8);
        let mix = |top: u8, under: u8, alpha: u8| ((u32::from(top) * u32::from(alpha) + u32::from(under) * u32::from(255 - alpha)) / 255) as u8;
        let (bits, w, h) = self.surface.pixels();
        let mut image = RgbImage::from_fn(w as u32, h as u32, |x, y| {
            let p = &bits[((y as i32 * w + x as i32) * 4) as usize..][..4];
            Rgb([over(p[2], 128, p[3]), over(p[1], 128, p[3]), over(p[0], 128, p[3])])
        });
        // The panel counts once it shows its content (both windows are centred on the same x).
        if let Some(p) = self.panel.as_ref().filter(|_| self.waiting.is_none())
            && let Ok(panel) = p.ui.window().take_snapshot()
        {
            let left = (w - panel.width() as i32) / 2;
            for (i, px) in panel.as_slice().iter().enumerate() {
                let (x, y) = (left + (i as u32 % panel.width()) as i32, i as u32 / panel.width());
                if px.a > 0 && x >= 0 && x < w && y < h as u32 {
                    let under = image.get_pixel_mut(x as u32, y);
                    *under = Rgb([mix(px.r, under[0], px.a), mix(px.g, under[1], px.a), mix(px.b, under[2], px.a)]);
                }
            }
        }
        image
    }
}
