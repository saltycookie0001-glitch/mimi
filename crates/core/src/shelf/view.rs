//! What a native panel needs from the shelf: the list, decoded thumbnails and the modules of a QR code.

use super::save::{commit, dirty};
use super::{Item, MAX_AGE_MS, dir, items, safe_id, settle, waiting};
use chrono::Local;
use qrcode::{Color, EcLevel, QrCode};

/// The list, newest first. It also expires old items (Mimi can run for weeks) and reads a freed index.
/// It takes the list lock and may write: not for the UI thread.
pub fn shelf_items() -> Vec<Item> {
    let mut list = items();
    let now = Local::now().timestamp_millis();
    if waiting() {
        if settle(&mut list) {
            commit(&mut list); // the index is free again: the old items come back
        }
    } else if !dirty() && list.iter().any(|i| !i.pinned && i.kind != "note" && now - i.at > MAX_AGE_MS) {
        commit(&mut list);
    }
    list.clone()
}

/// The thumbnail of an item as RGBA: width, height, pixels. None: no thumbnail, or not one that Mimi made.
pub fn thumb_rgba(id: &str) -> Option<(u32, u32, Vec<u8>)> {
    if !safe_id(id) {
        return None;
    }
    let path = dir().ok()?.join(format!("{id}.t.jpg"));
    // The size first: a file that someone put there must not take much memory.
    let (w, h) = image::image_dimensions(&path).ok()?;
    if w > 512 || h > 512 {
        return None;
    }
    let img = image::open(&path).ok()?.into_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

/// The modules of the QR code of a link: the width and width x width cells, true = dark. No quiet border.
pub fn qr_modules(text: &str) -> Option<(usize, Vec<bool>)> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M).ok()?;
    let width = code.width();
    Some((width, code.to_colors().into_iter().map(|c| c == Color::Dark).collect()))
}
