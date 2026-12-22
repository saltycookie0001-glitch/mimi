//! Watchers that feed the shelf, and the shared clipboard text writer.
//! 1. Clipboard: a picture put there by the snip overlay (Win+Shift+S) or the Snipping Tool.
//!    A normal Ctrl+C of a picture (browser, Paint) is ignored: the owner program must be on the list.
//! 2. Folder: new png/jpg files in Pictures\Screenshots (Snipping Tool autosave, Win+PrtScn).
//!
//! Both stay idle while the Settings switch is off (shelf_enable).

use super::{WATCH, add_image};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime};
use tauri::AppHandle;
use w62::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE, HWND};
use w62::Win32::Storage::FileSystem::{FILE_NOTIFY_CHANGE_FILE_NAME, FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification};
use w62::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardOwner, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use w62::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use w62::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};
use w62::Win32::System::Threading::{OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, WaitForSingleObject};
use w62::Win32::UI::Shell::{FOLDERID_Pictures, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use w62::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use w62::core::{HSTRING, PWSTR};

/// Programs that put a snip on the clipboard (the host differs between Windows builds).
const SNIP_OWNERS: &[&str] = &["screenclippinghost", "snippingtool", "snipandsketch", "screensketch", "shellexperiencehost"];
const MAX_PIXELS: u64 = 8192 * 8192;
const MAX_BYTES: usize = 64 * 1024 * 1024;

/// Size, time and source of the last adopted picture: one snip must make one item.
static LAST: Mutex<Option<(u32, u32, Instant, &'static str)>> = Mutex::new(None);
/// The clipboard and the folder thread both adopt: one at a time, so the check and the add are one step.
static ADOPT: Mutex<()> = Mutex::new(());

fn adopt(app: &AppHandle, bytes: &[u8], ext: &str, source: &'static str) {
    let _one_at_a_time = ADOPT.lock().unwrap_or_else(|e| e.into_inner());
    // The same snip arrives from the clipboard and from the autosave folder: keep the first.
    let dims = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
    let Some((w, h)) = dims else { return };
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return;
    }
    if let Some((lw, lh, at, src)) = *LAST.lock().unwrap_or_else(|e| e.into_inner())
        && (lw, lh) == (w, h) && src != source && at.elapsed() < Duration::from_secs(10)
    {
        return;
    }
    match add_image(app, bytes, ext) {
        Ok((w, h)) => *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((w, h, Instant::now(), source)),
        Err(e) => eprintln!("mimi: shelf could not add a picture: {e}"),
    }
}

// ---------- clipboard: text writer (shared) ----------

/// Opens the clipboard; another program may hold it for a moment.
pub(crate) fn open_clipboard() -> bool {
    for _ in 0..5 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    false
}

/// Puts plain text on the clipboard (the window has no keyboard focus, so the page cannot).
#[tauri::command(async)]
pub fn clipboard_write(text: String) -> Result<(), String> {
    if text.chars().count() > 20_000 {
        return Err("Too much text.".into());
    }
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    if !open_clipboard() {
        return Err("The clipboard is busy.".into());
    }
    let res = unsafe {
        (|| {
            EmptyClipboard().map_err(|e| e.to_string())?;
            let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).map_err(|e| e.to_string())?;
            let p = GlobalLock(mem) as *mut u16;
            if p.is_null() {
                let _ = GlobalFree(Some(mem));
                return Err("The clipboard is busy.".to_string());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
            let _ = GlobalUnlock(mem);
            // On success the clipboard owns the memory; on failure it is still ours to free.
            SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(mem.0))).map(|_| ()).map_err(|e| {
                let _ = GlobalFree(Some(mem));
                e.to_string()
            })
        })()
    };
    let _ = unsafe { CloseClipboard() };
    res
}

// ---------- clipboard: snip watcher ----------

/// Lower-case program name (no .exe) that owns the clipboard now.
fn owner_name() -> Option<String> {
    let hwnd: HWND = unsafe { GetClipboardOwner() }.ok()?;
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 520];
    let mut len = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut len) }.is_ok();
    let _ = unsafe { CloseHandle(h) };
    if !ok {
        return None;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    let stem = path.rsplit(['\\', '/']).next()?.rsplit_once('.').map(|(s, _)| s).unwrap_or("");
    Some(stem.to_ascii_lowercase())
}

/// A DIB (bitmap without file header) wrapped in a BMP file header, so the image crate can read it.
fn dib_to_bmp(dib: &[u8]) -> Option<Vec<u8>> {
    let u32at = |o: usize| dib.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let size = u32at(0)?;
    let bits = u32::from(u16::from_le_bytes([*dib.get(14)?, *dib.get(15)?]));
    let compression = u32at(16)?;
    let used = u32at(32)?;
    let masks = if size == 40 && compression == 3 { 12 } else { 0 };
    let colors = if used > 0 { used } else if bits <= 8 { 1 << bits } else { 0 };
    // Header values come from another program: checked math, and the pixels must start inside the data.
    let off = u64::from(size) + 14 + masks + u64::from(colors) * 4;
    if size < 40 || off > dib.len() as u64 + 14 {
        return None;
    }
    // Reject a huge picture before it is decoded (width, height at 4 and 8).
    let (w, h) = (i32::from_le_bytes(dib.get(4..8)?.try_into().ok()?), i32::from_le_bytes(dib.get(8..12)?.try_into().ok()?));
    if u64::from(w.unsigned_abs()) * u64::from(h.unsigned_abs()) > MAX_PIXELS {
        return None;
    }
    let off = off as u32;
    let mut out = Vec::with_capacity(dib.len() + 14);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(dib.len() as u32 + 14).to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&off.to_le_bytes());
    out.extend_from_slice(dib);
    Some(out)
}

/// The clipboard picture as PNG bytes (the "PNG" format when there is one, else the bitmap).
fn clipboard_png() -> Option<Vec<u8>> {
    let png_fmt = unsafe { RegisterClipboardFormatW(&HSTRING::from("PNG")) };
    let has_png = unsafe { IsClipboardFormatAvailable(png_fmt) }.is_ok();
    if !has_png && unsafe { IsClipboardFormatAvailable(u32::from(CF_DIB.0)) }.is_err() {
        return None;
    }
    if !open_clipboard() {
        return None;
    }
    let raw = unsafe {
        let fmt = if has_png { png_fmt } else { u32::from(CF_DIB.0) };
        GetClipboardData(fmt).ok().and_then(|h| {
            let mem = w62::Win32::Foundation::HGLOBAL(h.0);
            let len = GlobalSize(mem);
            let p = GlobalLock(mem) as *const u8;
            if p.is_null() {
                return None;
            }
            let v = (len > 0 && len <= MAX_BYTES).then(|| std::slice::from_raw_parts(p, len).to_vec());
            let _ = GlobalUnlock(mem);
            v
        })
    };
    let _ = unsafe { CloseClipboard() };
    let raw = raw?;
    if has_png {
        return Some(raw);
    }
    // Snips are opaque: drop the alpha byte (a plain 32-bit bitmap often has it zeroed).
    let img = image::load_from_memory(&dib_to_bmp(&raw)?).ok()?.to_rgb8();
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
}

fn clipboard_loop(app: AppHandle) {
    let any = hook!("MIMI_SHELF_ANY").is_some_and(|v| v == "1"); // test hook
    // Start from the current number: whatever is on the clipboard now is old news.
    let mut last = unsafe { GetClipboardSequenceNumber() };
    loop {
        std::thread::sleep(Duration::from_millis(400));
        let seq = unsafe { GetClipboardSequenceNumber() };
        if seq == last {
            continue;
        }
        last = seq;
        if !WATCH.load(Ordering::Relaxed) {
            continue; // the change is skipped, not queued: switching on later adopts nothing old
        }
        let ok = any || owner_name().is_some_and(|n| SNIP_OWNERS.contains(&n.as_str()));
        if !ok {
            continue;
        }
        // If the clipboard changed while it was read, the owner check above may not fit the data: skip.
        if let Some(png) = clipboard_png().filter(|_| unsafe { GetClipboardSequenceNumber() } == seq) {
            adopt(&app, &png, "png", "clip");
        }
    }
}

// ---------- folder watcher ----------

fn shots_dir() -> Option<PathBuf> {
    if let Some(d) = hook!("MIMI_SHOTS_DIR") {
        return Some(PathBuf::from(d)); // test hook
    }
    let p = unsafe { SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None) }.ok()?;
    let s = unsafe { p.to_string() }.ok();
    unsafe { w62::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _)) };
    Some(PathBuf::from(s?).join("Screenshots"))
}

fn picture_ext(p: &std::path::Path) -> Option<&'static str> {
    match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("png"),
        "jpg" | "jpeg" => Some("jpg"),
        _ => None,
    }
}

fn scan(app: &AppHandle, dir: &std::path::Path, seen: &mut HashSet<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Some(ext) = picture_ext(&p) else { continue };
        if !seen.insert(p.clone()) {
            continue;
        }
        let fresh = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|d| d < Duration::from_secs(20));
        if !fresh || !WATCH.load(Ordering::Relaxed) {
            continue;
        }
        // The writer may still be writing: wait until the size stops changing.
        let mut size = 0;
        for _ in 0..8 {
            std::thread::sleep(Duration::from_millis(300));
            let now = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            if now > 0 && now == size {
                break;
            }
            size = now;
        }
        if size == 0 || size > MAX_BYTES as u64 {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&p) {
            adopt(app, &bytes, ext, "folder");
        }
    }
}

fn folder_loop(app: AppHandle) {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    loop {
        let Some(dir) = shots_dir().filter(|d| d.is_dir()) else {
            std::thread::sleep(Duration::from_secs(30)); // the folder is made by the first screenshot
            continue;
        };
        // Everything already there is old news.
        if let Ok(rd) = std::fs::read_dir(&dir) {
            seen.extend(rd.flatten().map(|e| e.path()));
        }
        let Ok(h) = (unsafe { FindFirstChangeNotificationW(&HSTRING::from(dir.as_os_str()), false, FILE_NOTIFY_CHANGE_FILE_NAME) }) else {
            std::thread::sleep(Duration::from_secs(30));
            continue;
        };
        // The kernel wakes this thread on a change: no polling of the folder.
        loop {
            let r = unsafe { WaitForSingleObject(h, 1000) }.0;
            if r == 0 {
                let _ = unsafe { FindNextChangeNotification(h) };
                scan(&app, &dir, &mut seen);
            } else if r != 0x102 || !dir.is_dir() {
                break; // not a timeout: the handle failed or the folder is gone
            }
        }
        let _ = unsafe { FindCloseChangeNotification(h) };
        std::thread::sleep(Duration::from_secs(5));
    }
}

pub fn spawn(app: AppHandle) {
    let a = app.clone();
    std::thread::spawn(move || clipboard_loop(a));
    std::thread::spawn(move || folder_loop(app));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dib_header_offsets() {
        // 40-byte header, 24 bit, no masks, no colour table: pixels start at 54.
        let mut d = vec![0u8; 2000];
        d[0] = 40;
        d[14] = 24;
        let bmp = dib_to_bmp(&d).unwrap();
        assert_eq!(&bmp[..2], b"BM");
        assert_eq!(u32::from_le_bytes([bmp[10], bmp[11], bmp[12], bmp[13]]), 54);
        // 8 bit: 256 colours x 4 bytes.
        d[14] = 8;
        let bmp = dib_to_bmp(&d).unwrap();
        assert_eq!(u32::from_le_bytes([bmp[10], bmp[11], bmp[12], bmp[13]]), 54 + 1024);
        // bitfields (compression 3) adds 12 bytes of masks.
        d[14] = 32;
        d[16] = 3;
        let bmp = dib_to_bmp(&d).unwrap();
        assert_eq!(u32::from_le_bytes([bmp[10], bmp[11], bmp[12], bmp[13]]), 66);
        assert!(dib_to_bmp(&[1, 2]).is_none());
        // A header that claims more than the data has, or a huge picture, is refused.
        d[14] = 8;
        d[16] = 0;
        d[32..36].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(dib_to_bmp(&d).is_none());
        d[32..36].copy_from_slice(&0u32.to_le_bytes());
        d[4..8].copy_from_slice(&100_000i32.to_le_bytes());
        d[8..12].copy_from_slice(&100_000i32.to_le_bytes());
        assert!(dib_to_bmp(&d).is_none());
    }

    #[test]
    fn picture_types() {
        assert_eq!(picture_ext(std::path::Path::new("a.PNG")), Some("png"));
        assert_eq!(picture_ext(std::path::Path::new("a.jpeg")), Some("jpg"));
        assert_eq!(picture_ext(std::path::Path::new("a.txt")), None);
    }
}
