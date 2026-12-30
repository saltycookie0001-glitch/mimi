//! The real desktop of a pick: GetCursorPos, one small BitBlt and the low-level mouse hook. All physical px of the
//! virtual screen (negative left of or above the primary monitor), whatever the scale of the monitors.

use super::{CELLS, Click, Screen};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, Ordering::SeqCst};
use std::time::{Duration, Instant};
use w62::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use w62::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ, ReleaseDC, SRCCOPY,
    SelectObject,
};
use w62::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use w62::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_RETURN};
use w62::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowThreadProcessId, HC_ACTION, HHOOK, MSG, MSLLHOOKSTRUCT, MsgWaitForMultipleObjects, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, SM_SWAPBUTTON, SetWindowsHookExW, UnhookWindowsHookEx, WH_MOUSE_LL, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP,
};

/// Bit 0: the left button was taken and is down; bit 1: the right one.
static DOWN: AtomicU8 = AtomicU8::new(0);
/// The released click: 0 none, 1 left, 2 right.
static CLICK: AtomicU8 = AtomicU8::new(0);
/// A left press that the pick thread has not looked at yet.
static PRESSED: AtomicBool = AtomicBool::new(false);
static LEFT_X: AtomicI32 = AtomicI32::new(0);
static LEFT_Y: AtomicI32 = AtomicI32::new(0);
/// The pick is decided: no new press is taken.
static ENDING: AtomicBool = AtomicBool::new(false);
/// The owner swapped the mouse buttons (the hook sees the physical ones).
static SWAPPED: AtomicBool = AtomicBool::new(false);
/// Set while a hook of ours is installed (tests look at it).
static HOOKED: AtomicBool = AtomicBool::new(false);

/// What the hook does with one mouse message: true keeps it from the other programs. A release is taken only when its
/// press was, so a button that was down before the pick ends where it began.
pub(super) fn button(msg: u32, at: (i32, i32)) -> bool {
    let bit = match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK => 1,
        WM_RBUTTONDOWN | WM_RBUTTONUP | WM_RBUTTONDBLCLK => 2,
        _ => return false,
    };
    if msg == WM_LBUTTONUP || msg == WM_RBUTTONUP {
        let taken = DOWN.fetch_and(!bit, SeqCst) & bit != 0;
        if taken {
            CLICK.store(bit, SeqCst);
        }
        return taken;
    }
    if ENDING.load(SeqCst) {
        return false;
    }
    if bit == 1 {
        LEFT_X.store(at.0, SeqCst);
        LEFT_Y.store(at.1, SeqCst);
        PRESSED.store(true, SeqCst);
    }
    DOWN.fetch_or(bit, SeqCst);
    true
}

/// The message as the owner means it: with swapped buttons the physical right one is the main one.
pub(super) fn meant(msg: u32, swapped: bool) -> u32 {
    match msg {
        WM_LBUTTONDOWN if swapped => WM_RBUTTONDOWN,
        WM_LBUTTONUP if swapped => WM_RBUTTONUP,
        WM_RBUTTONDOWN if swapped => WM_LBUTTONDOWN,
        WM_RBUTTONUP if swapped => WM_LBUTTONUP,
        other => other,
    }
}

/// Only atomics here: the whole mouse waits for this function.
unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION of WH_MOUSE_LL, Windows passes a MSLLHOOKSTRUCT that lives for this call.
        let pt = unsafe { (*(lparam.0 as *const MSLLHOOKSTRUCT)).pt };
        if button(meant(wparam.0 as u32, SWAPPED.load(SeqCst)), (pt.x, pt.y)) {
            return LRESULT(1);
        }
    }
    // SAFETY: the arguments that Windows gave.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// A memory picture of CELLS x CELLS that pixels are copied into.
struct Square {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
}

impl Square {
    fn new() -> Option<Self> {
        let side = CELLS as i32;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: side, biHeight: -side, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        // SAFETY: a memory DC with its own DIB section; Drop frees both.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let old = SelectObject(dc, bitmap.into());
            Some(Self { dc, bitmap, old, bits: bits.cast() })
        }
    }

    /// The square of `from` with `at` in the middle.
    fn read(&mut self, from: HDC, at: (i32, i32)) -> Option<Vec<u32>> {
        let (side, half) = (CELLS as i32, CELLS as i32 / 2);
        // SAFETY: both DCs are alive; the DIB holds CELLS * CELLS pixels of 4 bytes and GDI is done after GdiFlush.
        unsafe {
            // What lies outside the desktop is not copied: it stays black, not the last look's pixels.
            std::ptr::write_bytes(self.bits, 0, CELLS * CELLS);
            BitBlt(self.dc, 0, 0, side, side, Some(from), at.0 - half, at.1 - half, SRCCOPY).ok()?;
            let _ = GdiFlush();
            Some(std::slice::from_raw_parts(self.bits, CELLS * CELLS).iter().map(|p| p & 0x00FF_FFFF).collect())
        }
    }
}

impl Drop for Square {
    fn drop(&mut self) {
        // SAFETY: the objects made in `new`, released once.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// The pixels around `at` of any device context, 0x00RRGGBB: the screen in the app, a memory picture in a test.
pub fn read_cells(from: HDC, at: (i32, i32)) -> Option<Vec<u32>> {
    Square::new()?.read(from, at)
}

/// Made and dropped on the pick thread. Only one lives at a time (pick::BUSY).
pub struct WinScreen {
    hook: HHOOK,
    square: Square,
}

impl WinScreen {
    pub fn new() -> Option<Self> {
        // SAFETY: this thread only. Then the cursor, the hook and the screen DC all speak physical px.
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let square = Square::new()?;
        DOWN.store(0, SeqCst);
        CLICK.store(0, SeqCst);
        PRESSED.store(false, SeqCst);
        ENDING.store(false, SeqCst);
        // SAFETY: a plain query.
        SWAPPED.store(unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0, SeqCst);
        // SAFETY: `hook` lives as long as the program; this thread pumps messages in `wait`.
        let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0) }.ok()?;
        HOOKED.store(true, SeqCst);
        Some(Self { hook, square })
    }
}

impl Drop for WinScreen {
    fn drop(&mut self) {
        // SAFETY: the hook that `new` installed, removed once, on its thread. (Windows also removes it with the thread.)
        let _ = unsafe { UnhookWindowsHookEx(self.hook) };
        HOOKED.store(false, SeqCst);
    }
}

impl Screen for WinScreen {
    fn cursor(&mut self) -> Option<(i32, i32)> {
        let mut p = POINT::default();
        // SAFETY: a valid out-structure.
        unsafe { GetCursorPos(&mut p) }.ok().map(|()| (p.x, p.y))
    }

    fn cells(&mut self, at: (i32, i32)) -> Option<Vec<u32>> {
        // SAFETY: the screen DC is released at once.
        unsafe {
            let dc = GetDC(None);
            if dc.is_invalid() {
                return None;
            }
            let cells = self.square.read(dc, at);
            ReleaseDC(None, dc);
            cells
        }
    }

    fn foreground(&mut self) -> usize {
        // A window of Mimi itself (her closing panel) counts as none: going there is no focus loss.
        let mut owner = 0;
        // SAFETY: plain queries with a valid out-value.
        unsafe {
            let front = GetForegroundWindow();
            GetWindowThreadProcessId(front, Some(&mut owner));
            if owner == std::process::id() { 0 } else { front.0 as usize }
        }
    }

    fn click(&mut self) -> Option<Click> {
        match CLICK.swap(0, SeqCst) {
            1 => Some(Click::Left((LEFT_X.load(SeqCst), LEFT_Y.load(SeqCst)))),
            2 => Some(Click::Right),
            _ => None,
        }
    }

    fn press(&mut self) -> Option<(i32, i32)> {
        PRESSED.swap(false, SeqCst).then(|| (LEFT_X.load(SeqCst), LEFT_Y.load(SeqCst)))
    }

    fn ending(&mut self) {
        ENDING.store(true, SeqCst);
    }

    fn held(&mut self) -> bool {
        // Enter or Esc still down: once free, its repeats would go to the program below.
        // SAFETY: a plain query of two keys.
        let key = [VK_RETURN, VK_ESCAPE].iter().any(|k| unsafe { GetAsyncKeyState(i32::from(k.0)) } < 0);
        key || DOWN.load(SeqCst) != 0
    }

    /// Every mouse move wakes this thread: the wait goes on to its end, so that the screen is not read more often
    /// than once per tick. A press or a click ends it at once. It always pumps, so the hook is served.
    fn wait(&mut self, limit: Duration) {
        let mut msg = MSG::default();
        let from = Instant::now();
        loop {
            let left = limit.saturating_sub(from.elapsed());
            // SAFETY: a plain wait and the usual message pump of this thread; the hook runs inside PeekMessageW.
            unsafe {
                MsgWaitForMultipleObjects(None, false, (left.as_millis() as u32).max(1), QS_ALLINPUT);
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            if CLICK.load(SeqCst) != 0 || PRESSED.load(SeqCst) || from.elapsed() >= limit {
                break;
            }
        }
    }
}
