//! Eyes glance at a newly opened window: a WinEvent hook (event driven, no polling) sees a top-level window appear
//! and tells the host where its centre is. The hook thread exists only while the Settings switch is on.
//! Moved from the Tauri app; only the way out changed (a callback in place of the "glance" event).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

static ENABLED: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);
static TID: AtomicU32 = AtomicU32::new(0);
static LAST: AtomicU64 = AtomicU64::new(0);
type OnGlance = Box<dyn Fn(f64, f64) + Send + Sync>;
static ON: OnceLock<OnGlance> = OnceLock::new();
static EPOCH: OnceLock<Instant> = OnceLock::new();

const GAP_MS: u64 = 4000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

/// What the hook callback learned about a window that was just shown.
pub struct Info<'a> {
    pub top_level: bool,
    pub owned: bool,
    pub visible: bool,
    pub cloaked: bool,
    pub style: u32,
    pub exstyle: u32,
    pub w: i32,
    pub h: i32,
    pub class: &'a str,
}

/// A window big enough to matter: a normal, visible, uncloaked, top-level window with a title bar, no owner, 240x160 or more.
pub fn wanted(i: &Info) -> bool {
    i.top_level
        && !i.owned
        && i.visible
        && !i.cloaked
        && i.style & WS_CAPTION == WS_CAPTION
        && i.exstyle & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) == 0
        && i.w >= 240
        && i.h >= 160
        && !matches!(i.class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// At most one glance per 4 s. `last` is 0 when there was none yet, else the time of the last one plus 1.
pub fn rate_ok(last: u64, now_ms: u64) -> bool {
    last == 0 || now_ms + 1 >= last + GAP_MS
}

/// Sets the listener once. It gets the centre of the new window in physical screen pixels, runs on the hook thread
/// and must only queue.
pub fn on_glance(on: impl Fn(f64, f64) + Send + Sync + 'static) {
    let _ = ON.set(Box::new(on));
}

/// The Settings switch "Eyes notice new windows".
pub fn enable(on: bool) {
    ENABLED.store(on, Ordering::SeqCst);
    if on {
        start();
    } else {
        stop();
    }
}

/// Switches the watch off and waits (not longer than `limit`) until its hook is gone: for exit.
pub fn stop_and_wait(limit: std::time::Duration) -> bool {
    enable(false);
    let until = Instant::now() + limit;
    while RUNNING.load(Ordering::SeqCst) && Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(5));
        stop(); // a thread that was still starting had no id for the first post
    }
    !RUNNING.load(Ordering::SeqCst)
}

/// A screen point as the eyes use it: relative to Mimi's window, in logical pixels.
pub fn relative((x, y): (f64, f64), (win_x, win_y): (i32, i32), scale: f64) -> (f64, f64) {
    (((x - f64::from(win_x)) / scale).round(), ((y - f64::from(win_y)) / scale).round())
}

fn stop() {
    use w62::Win32::Foundation::{LPARAM, WPARAM};
    use w62::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
    let t = TID.load(Ordering::SeqCst);
    if t != 0 {
        // SAFETY: plain message post to our own hook thread; a failure only means it is already gone.
        let _ = unsafe { PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

fn start() {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let hooked = run();
        TID.store(0, Ordering::SeqCst);
        RUNNING.store(false, Ordering::SeqCst);
        // Switched off and on again while this thread was leaving: start a new one (not after a failed hook: no retry loop).
        if hooked && ENABLED.load(Ordering::SeqCst) {
            start();
        }
    });
}

fn run() -> bool {
    use w62::Win32::System::Threading::GetCurrentThreadId;
    use w62::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent};
    use w62::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, MSG, PM_NOREMOVE, PeekMessageW};
    const EVENT_OBJECT_SHOW: u32 = 0x8002;
    const WINEVENT_OUTOFCONTEXT: u32 = 0;
    const WINEVENT_SKIPOWNPROCESS: u32 = 2;
    let mut msg = MSG::default();
    // SAFETY: `msg` is a valid out-structure. The first Peek makes this thread's message queue, so WM_QUIT can reach it.
    let _ = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE) };
    // SAFETY: the callback matches WINEVENTPROC and does not touch thread-local state.
    let hook = unsafe { SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_show), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) };
    if hook.0.is_null() {
        return false;
    }
    // SAFETY: plain query.
    TID.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
    if ENABLED.load(Ordering::SeqCst) {
        // SAFETY: the usual message loop; out-of-context hooks need it. It ends with WM_QUIT (GetMessageW returns 0).
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            // SAFETY: `msg` came from GetMessageW.
            unsafe { DispatchMessageW(&msg) };
        }
    }
    // SAFETY: `hook` came from SetWinEventHook above.
    let _ = unsafe { UnhookWinEvent(hook) };
    true
}

unsafe extern "system" fn on_show(_: w62::Win32::UI::Accessibility::HWINEVENTHOOK, _: u32, hwnd: w62::Win32::Foundation::HWND, id_object: i32, id_child: i32, _: u32, _: u32) {
    use w62::Win32::Foundation::RECT;
    use w62::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmGetWindowAttribute};
    use w62::Win32::UI::WindowsAndMessaging::{GA_ROOT, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW, GetWindow, GetWindowLongW, GetWindowRect, IsWindowVisible};
    if id_object != 0 || id_child != 0 || hwnd.0.is_null() || !ENABLED.load(Ordering::SeqCst) {
        return;
    }
    let now = EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64;
    if !rate_ok(LAST.load(Ordering::SeqCst), now) {
        return;
    }
    // SAFETY: plain window queries on a handle Windows just gave us; each fails softly when the window is gone.
    unsafe {
        let mut rc = RECT::default();
        let mut cloaked = 0u32;
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class).max(0) as usize;
        let _ = GetWindowRect(hwnd, &mut rc);
        let _ = DwmGetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(14), (&mut cloaked as *mut u32).cast(), 4); // DWMWA_CLOAKED
        let cls = String::from_utf16_lossy(&class[..n.min(64)]);
        let info = Info {
            top_level: GetAncestor(hwnd, GA_ROOT) == hwnd,
            owned: GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.0.is_null()),
            visible: IsWindowVisible(hwnd).as_bool(),
            cloaked: cloaked != 0,
            style: GetWindowLongW(hwnd, GWL_STYLE) as u32,
            exstyle: GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
            w: rc.right - rc.left,
            h: rc.bottom - rc.top,
            class: &cls,
        };
        if !wanted(&info) {
            return;
        }
        let Some(on) = ON.get() else { return };
        LAST.store(now + 1, Ordering::SeqCst);
        on(f64::from(rc.left + rc.right) / 2.0, f64::from(rc.top + rc.bottom) / 2.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok() -> Info<'static> {
        Info { top_level: true, owned: false, visible: true, cloaked: false, style: WS_CAPTION | 0x10000, exstyle: 0, w: 800, h: 600, class: "Notepad" }
    }

    #[test]
    fn a_screen_point_relative_to_the_window() {
        assert_eq!(relative((1100.0, 250.0), (100, 0), 1.25), (800.0, 200.0));
    }

    #[test]
    fn a_normal_window_counts() {
        assert!(wanted(&ok()));
    }

    #[test]
    fn small_hidden_tool_or_owned_windows_do_not() {
        assert!(!wanted(&Info { w: 239, ..ok() }));
        assert!(!wanted(&Info { h: 159, ..ok() }));
        assert!(!wanted(&Info { visible: false, ..ok() }));
        assert!(!wanted(&Info { cloaked: true, ..ok() }));
        assert!(!wanted(&Info { owned: true, ..ok() }));
        assert!(!wanted(&Info { top_level: false, ..ok() }));
        assert!(!wanted(&Info { exstyle: WS_EX_TOOLWINDOW, ..ok() }));
        assert!(!wanted(&Info { exstyle: WS_EX_NOACTIVATE, ..ok() }));
        assert!(!wanted(&Info { style: 0x10000, ..ok() }), "no title bar (splash screen)");
        assert!(!wanted(&Info { class: "Progman", ..ok() }));
    }

    #[test]
    fn at_most_one_glance_per_four_seconds() {
        assert!(rate_ok(0, 0), "the first one");
        let last = 10_000 + 1;
        assert!(!rate_ok(last, 10_000));
        assert!(!rate_ok(last, 13_998));
        assert!(rate_ok(last, 14_000));
    }
}
