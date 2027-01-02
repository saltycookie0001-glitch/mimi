//! The Windows side: a message-only window that Windows tells about each clipboard change (no polling), and the read.
//! Private marks: https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats ("Cloud Clipboard and
//! Clipboard History Formats"). "Clipboard Viewer Ignore" is the older convention of password managers.

use super::{MAX_CHARS, STATE, changed, lock};
use w62::Win32::Foundation::{HGLOBAL, LPARAM, WPARAM};
use w62::Win32::System::DataExchange::{AddClipboardFormatListener, CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, RegisterClipboardFormatW, RemoveClipboardFormatListener};
use w62::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use w62::Win32::System::Ole::CF_UNICODETEXT;
use w62::Win32::System::Threading::GetCurrentThreadId;
use w62::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE, WM_QUIT,
};
use w62::core::{HSTRING, w};

const EXCLUDE: &str = "ExcludeClipboardContentFromMonitorProcessing";
const HISTORY: &str = "CanIncludeInClipboardHistory";
const IGNORE: &str = "Clipboard Viewer Ignore";

/// The marks first: `text` is not called for a private copy. A history mark that cannot be read counts as "no".
fn unmarked(has: impl Fn(&str) -> bool, value: impl Fn(&str) -> Option<u32>, text: impl FnOnce() -> Option<String>) -> Option<String> {
    if has(EXCLUDE) || has(IGNORE) || (has(HISTORY) && value(HISTORY).is_none_or(|v| v == 0)) {
        return None;
    }
    text()
}

fn format(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}

/// Runs `read` on the locked memory of one format. The clipboard must be open.
fn with_block<T>(format: u32, read: impl FnOnce(*const u8, usize) -> Option<T>) -> Option<T> {
    // SAFETY: the clipboard is open; the block is locked while it is read and unlocked before the clipboard closes.
    unsafe {
        let mem = HGLOBAL(GetClipboardData(format).ok()?.0);
        let len = GlobalSize(mem);
        let p = GlobalLock(mem) as *const u8;
        if p.is_null() {
            return None;
        }
        let out = read(p, len);
        let _ = GlobalUnlock(mem);
        out
    }
}

/// The text now on the clipboard, None when there is none, it is private or too long, or the clipboard stays busy.
fn read() -> Option<String> {
    let unicode = u32::from(CF_UNICODETEXT.0);
    // SAFETY: plain query; a picture or a file list never opens the clipboard.
    if unsafe { IsClipboardFormatAvailable(unicode) }.is_err() || !crate::shelf::clip::open_clipboard() {
        return None;
    }
    // One open session, so the marks belong to this text.
    let out = unmarked(
        // A name that cannot be registered cannot be checked: treat the copy as marked.
        |name| {
            let f = format(name);
            // SAFETY: plain query.
            f == 0 || unsafe { IsClipboardFormatAvailable(f) }.is_ok()
        },
        // SAFETY: the length is checked; read unaligned.
        |name| with_block(format(name), |p, len| (len >= 4).then(|| unsafe { p.cast::<u32>().read_unaligned() })),
        || {
            with_block(unicode, |p, len| {
                // A character takes one or two units: more than this is too long for sure.
                let most = MAX_CHARS * 2;
                // SAFETY: the block is `len` bytes, and clipboard memory is aligned for u16.
                let units = unsafe { std::slice::from_raw_parts(p.cast::<u16>(), (len / 2).min(most + 1)) };
                let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
                (end <= most).then(|| String::from_utf16_lossy(&units[..end]))
            })
        },
    );
    // SAFETY: opened above.
    let _ = unsafe { CloseClipboard() };
    out
}

/// The listener thread of one "on". It ends on WM_QUIT.
pub(super) fn listen(session: u64) {
    let mut msg = MSG::default();
    // SAFETY: the first Peek makes this thread's message queue, so WM_QUIT can reach it.
    let _ = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE) };
    // SAFETY: a window of a built-in class, never shown.
    let window = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) };
    let Ok(window) = window else { return };
    // SAFETY: our own window.
    if unsafe { AddClipboardFormatListener(window) }.is_ok() {
        let current = {
            let mut s = lock(&STATE);
            let current = s.session == session;
            if current {
                // SAFETY: plain query.
                s.thread = unsafe { GetCurrentThreadId() };
            }
            current
        };
        // SAFETY: the usual message loop; GetMessageW returns 0 on WM_QUIT.
        while current && unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            if msg.message == WM_CLIPBOARDUPDATE {
                // The read is done before the lock is taken: another program may answer slowly.
                if let Some(text) = read() {
                    let added = lock(&STATE).add(session, text);
                    if added {
                        changed();
                    }
                }
            } else {
                // SAFETY: `msg` came from GetMessageW.
                unsafe { DispatchMessageW(&msg) };
            }
        }
        // SAFETY: added above.
        let _ = unsafe { RemoveClipboardFormatListener(window) };
    }
    // SAFETY: made by this thread.
    let _ = unsafe { DestroyWindow(window) };
}

/// Ends a listener thread; 0: it has none yet, and it sees the new session before it waits.
pub(super) fn quit(thread: u32) {
    if thread != 0 {
        // SAFETY: a plain post; a failure means the thread is gone already.
        let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(mark: &str, value: Option<u32>) -> Option<String> {
        unmarked(|name| name == mark, |_| value, || Some("secret".into()))
    }

    #[test]
    fn a_marked_copy_is_never_read() {
        for (mark, value) in [(EXCLUDE, None), (EXCLUDE, Some(1)), (IGNORE, None), (HISTORY, Some(0)), (HISTORY, None)] {
            let read = unmarked(|name| name == mark, |_| value, || panic!("the text of a private copy was read"));
            assert_eq!(read, None, "{mark} {value:?}");
        }
    }

    #[test]
    fn an_unmarked_or_allowed_copy_is_read() {
        assert!(with("", None).is_some());
        assert!(with(HISTORY, Some(1)).is_some());
    }
}
