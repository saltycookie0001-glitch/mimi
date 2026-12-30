//! Reads plain text from the clipboard for the link watcher. The text is handed back once and never stored here.
//! The watcher asks for the sequence number first and opens the clipboard only when it changed,
//! so other programs are not blocked every 700 ms.

use w62::Win32::Foundation::HGLOBAL;
use w62::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable};
use w62::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use w62::Win32::System::Ole::CF_UNICODETEXT;

/// Bigger text is not a calendar link.
const MAX_CHARS: usize = 4096;

pub fn seq() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Is there text on the clipboard at all? (A None from text() with this true means the clipboard was busy.)
pub fn available() -> bool {
    unsafe { IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT.0)) }.is_ok()
}

/// Empties the clipboard when it still holds exactly this link (the secret must not stay there). The clipboard history
/// (Win+V) keeps its own entry: Windows lets no program remove one, so the panel asks the owner to delete it.
pub fn clear_if_holds(url: &str) -> bool {
    if !text().and_then(|t| super::link::parse(&t).ok()).is_some_and(|l| l.url == url) || !crate::shelf::clip::open_clipboard() {
        return false;
    }
    // SAFETY: the clipboard is open and closed again right here.
    let ok = unsafe { EmptyClipboard() }.is_ok();
    let _ = unsafe { CloseClipboard() };
    ok
}

pub fn text() -> Option<String> {
    if unsafe { IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT.0)) }.is_err() || !crate::shelf::clip::open_clipboard() {
        return None;
    }
    // SAFETY: the clipboard is open; the block is locked while it is read and unlocked before the clipboard closes.
    let out = unsafe {
        (|| {
            let h = GetClipboardData(u32::from(CF_UNICODETEXT.0)).ok()?;
            let mem = HGLOBAL(h.0);
            let max = GlobalSize(mem) / 2;
            let p = GlobalLock(mem) as *const u16;
            if p.is_null() {
                return None;
            }
            let s = std::slice::from_raw_parts(p, max);
            let end = s.iter().position(|&c| c == 0).unwrap_or(max);
            let r = Some(if end <= MAX_CHARS { String::from_utf16_lossy(&s[..end]) } else { String::new() }); // too big: an empty text, so the watcher does not read it again and again
            let _ = GlobalUnlock(mem);
            r
        })()
    };
    let _ = unsafe { CloseClipboard() };
    out
}
