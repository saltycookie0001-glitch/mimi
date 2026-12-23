//! Test hook MIMI_TEST_EMITS=1 (or 2: no cursor events) (debug or --features testhooks only): the real Rust threads cannot be fed by a
//! test that must not touch the mouse or play sound, so this sends the three busiest events at real rates:
//! "cursor" (60/s, with a send stamp "t" so the page can measure delay), "media" (1/s, with a 100 KB cover)
//! and "level" (30/s). It lets a CDP run exercise the Rust to WebView2 path for minutes.
use std::{thread, time::Duration};
use tauri::{AppHandle, Emitter, WebviewWindow};

/// A 24-bit BMP as a data: URL. Big: 256x128 (about 130 KB of base64). Small: 16x16 (about 1 KB).
fn cover(small: bool) -> String {
    let (w, h) = if small { (16usize, 16usize) } else { (256usize, 128usize) };
    let size = 54 + w * h * 3;
    let mut b = Vec::with_capacity(size);
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&(size as u32).to_le_bytes());
    b.extend_from_slice(&[0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0]);
    b.extend_from_slice(&(w as u32).to_le_bytes());
    b.extend_from_slice(&(h as u32).to_le_bytes());
    b.extend_from_slice(&[1, 0, 24, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    for y in 0..h {
        for x in 0..w {
            b.extend_from_slice(&[(x * 255 / w) as u8, (y * 255 / h) as u8, 160]);
        }
    }
    format!("data:image/bmp;base64,{}", crate::media::base64(&b))
}

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

pub fn spawn(app: &AppHandle, win: &WebviewWindow) {
    // "1": cursor, media (100 KB cover) and level. "2": media (1 KB cover) and level only (a still mouse, like a real listening session).
    let mode = hook!("MIMI_TEST_EMITS");
    if !matches!(mode.as_deref(), Some("1" | "2")) {
        return;
    }
    let with_cursor = mode.as_deref() == Some("1");
    let small = !with_cursor; // "2": a small cover, so the cover decode does not drown the numbers
    let (a, w) = (app.clone(), win.clone());
    thread::spawn(move || {
        if !with_cursor {
            return;
        }
        for i in std::iter::successors(Some(0u64), |i| Some(i.wrapping_add(1))) {
            thread::sleep(Duration::from_millis(16));
            let ph = i as f64 / 20.0;
            let _ = w.emit("cursor", serde_json::json!({ "x": (240.0 + ph.cos() * 200.0).round(), "y": (20.0 + ph.sin().abs() * 90.0).round(), "t": now_ms() as u64 }));
        }
    });
    let a2 = a.clone();
    thread::spawn(move || {
        for i in std::iter::successors(Some(0u64), |i| Some(i.wrapping_add(1))) {
            thread::sleep(Duration::from_millis(33));
            let _ = a2.emit("level", ((i as f64 / 6.0).sin().abs() * 0.6 * 100.0).round() / 100.0);
        }
    });
    thread::spawn(move || {
        let art = cover(small);
        for i in std::iter::successors(Some(0u64), |i| Some(i.wrapping_add(1))) {
            let m = serde_json::json!({ "title": "Mimi test track", "artist": "Mimi test", "app": "Spotify.exe", "playing": true, "position": (i % 200) as f64, "duration": 240.0, "art": art });
            let _ = a.emit("media", m);
            thread::sleep(Duration::from_secs(1));
        }
    });
}
