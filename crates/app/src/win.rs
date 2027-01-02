//! The two pet windows. The visual window never takes input; a body-shaped, all but invisible window above it takes
//! the click of the closed pet. So clicks on the shadow and around the body reach the app below. While a panel is open
//! the panel window takes the clicks and the hit window is hidden. From mimi-rust/src/win.rs.

use crate::events::{Ev, push};
use crate::host::Sig;
use crate::log::note;
use crate::motion::Shape;
use crate::pet::maths::row_span;
use mimi_shell::hotkey::Key;
use mimi_shell::tray::Cmd;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Instant;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, IsWindowEnabled, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2,
};
use windows::Win32::UI::Input::{
    GetRawInputData, GetRegisteredRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Result, w};

pub const WM_TICK: u32 = WM_APP + 1;
/// Test messages (accepted only with --log-input): no OS input is injected. lparam = screen point.
pub const WM_TEST_CURSOR: u32 = WM_APP + 2;
pub const WM_TEST_DOWN: u32 = WM_APP + 3;
/// Test messages for the pictures and the colour; wparam is the picture number or the row of the colour.
pub const WM_TEST_DUMP: u32 = WM_APP + 4;
pub const WM_TEST_THEME: u32 = WM_APP + 5;
pub const WM_TEST_DUMP_MOVE: u32 = WM_APP + 6;
/// Test: wparam picks a signal of host.rs (`test_signal`), lparam = screen point for the glance.
pub const WM_TEST_HOST: u32 = WM_APP + 7;

pub static TEST_MESSAGES: AtomicBool = AtomicBool::new(false);
pub static OFF_SCREEN: AtomicBool = AtomicBool::new(false);
/// A full-screen app is in front: no window of ours may appear (island/host.rs).
static COVERED: AtomicBool = AtomicBool::new(false);

pub fn set_covered(on: bool) {
    COVERED.store(on, Relaxed);
}

/// Hides a window, or shows it without taking the keyboard.
pub fn set_visible(hwnd: HWND, show: bool) {
    // SAFETY: a window of this thread; a dead handle only fails.
    let _ = unsafe { ShowWindow(hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
}

/// The signal of a test message, by its number.
fn test_signal(n: usize, (x, y): (i32, i32)) -> Option<Sig> {
    let tray = [Cmd::StopAlarm, Cmd::Settings, Cmd::Voice, Cmd::Spotify, Cmd::Autostart, Cmd::Update, Cmd::Quit];
    Some(match n {
        1..=7 => Sig::Tray(tray[n - 1]),
        11 => Sig::Key(Key::Note),
        12 => Sig::Key(Key::Today),
        13 => Sig::Key(Key::Color),
        14 => Sig::Key(Key::Tuck),
        // Enter, Esc, left and right click of a made-up pick.
        15..=18 => Sig::TestPick(n as u8 - 14),
        20 | 21 => Sig::TestCover(n == 20),
        30 => Sig::Glance(f64::from(x), f64::from(y)),
        40 => Sig::TestVolume(x.clamp(0, 100) as u8),
        _ => return None,
    })
}

const CLASS: PCWSTR = w!("MimiNativeDevBody");
const HIT_CLASS: PCWSTR = w!("MimiNativeDevHit");

/// The screen point, the y in the window and the time of a press.
type Press = ((i32, i32), i32, Instant);

thread_local! {
    /// Where the left button went down (screen px, and the y in the hit window) and when.
    static PRESS: Cell<Option<Press>> = const { Cell::new(None) };
    /// The cursor is on the hit window (only followed while tucked).
    static OVER: Cell<bool> = const { Cell::new(false) };
}

/// Mimi is tucked to the screen edge (island/tuck.rs): the hit window has its own cursor, hover and pull.
static TUCKED: AtomicBool = AtomicBool::new(false);

pub fn set_tucked(on: bool) {
    TUCKED.store(on, Relaxed);
    // The next move over the hit window is a new hover.
    OVER.set(false);
}

pub fn tucked() -> bool {
    TUCKED.load(Relaxed)
}

/// Logical px of a client px of this window.
fn logical(hwnd: HWND, px: i32) -> f64 {
    // SAFETY: a plain query.
    f64::from(px) * 96.0 / f64::from(unsafe { GetDpiForWindow(hwnd) }.max(96))
}

/// The cursor moves over the closed pet: the hover and the pull of the tucked line.
fn moved(hwnd: HWND, (_, y): (i32, i32)) {
    if !TUCKED.load(Relaxed) {
        return;
    }
    if !OVER.replace(true) {
        let mut leave = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
        // SAFETY: our own window; the answer is WM_MOUSELEAVE, once.
        let _ = unsafe { TrackMouseEvent(&mut leave) };
        push(Ev::Hover(true));
    }
    // Only the way back is live; tucking is decided at the release.
    if let Some((_, y0, _)) = PRESS.get()
        && crate::rules::pulls(logical(hwnd, y - y0))
    {
        PRESS.set(None);
        // SAFETY: the capture of this window.
        let _ = unsafe { ReleaseCapture() };
        push(Ev::Untuck);
    }
}

/// The visual window in physical px.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layout {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f32,
    /// Canvas width in logical px; the face is at its centre.
    pub canvas_w: f32,
}

#[derive(Clone, Copy)]
pub struct Windows {
    pub visual: HWND,
    pub hit: HWND,
}

impl Windows {
    pub fn new() -> Result<Self> {
        // SAFETY: plain class and window creation on this thread.
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            for (name, brush) in [(CLASS, HBRUSH::default()), (HIT_CLASS, HBRUSH(GetStockObject(BLACK_BRUSH).0))] {
                let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, hCursor: LoadCursorW(None, IDC_ARROW)?, hbrBackground: brush, lpszClassName: name, ..Default::default() };
                if RegisterClassW(&class) == 0 {
                    return Err(windows::core::Error::from_thread());
                }
            }
            let base = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let make = |ex, class, title| CreateWindowExW(ex, class, title, WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None);
            let visual = make(base | WS_EX_TRANSPARENT, CLASS, w!("Mimi native dev body"))?;
            let hit = make(base, HIT_CLASS, w!("Mimi native dev hit"))?;
            SetLayeredWindowAttributes(hit, COLORREF(0), 1, LWA_ALPHA)?;
            Ok(Self { visual, hit })
        }
    }

    /// Mouse input as a wake signal, also while other windows have the focus: no polling at rest. A process has one
    /// mouse registration, and winit makes its own when it creates the event loop: call this after that.
    pub fn listen(&self) -> Result<()> {
        let mouse = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: self.visual };
        // SAFETY: a valid device list.
        unsafe { RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32) }
    }

    /// True while the process's mouse registration still points at the pet (nothing replaced it): for the log.
    pub fn listening(&self) -> bool {
        let mut list = [RAWINPUTDEVICE::default(); 8];
        let mut count = list.len() as u32;
        // SAFETY: the list holds `count` entries.
        let got = unsafe { GetRegisteredRawInputDevices(Some(list.as_mut_ptr()), &mut count, size_of::<RAWINPUTDEVICE>() as u32) };
        got != u32::MAX && list[..got as usize].iter().any(|d| d.usUsagePage == 1 && d.usUsage == 2 && d.hwndTarget == self.visual)
    }

    /// Shows the click window over the closed body of a visual window at `layout`.
    pub fn show_hit(&self, layout: Layout, body: Shape) {
        let px = |v: f32| (v * layout.scale).round() as i32;
        let (w, h) = (px(body.w), px(body.h));
        // SAFETY: moves of our own window.
        unsafe {
            let _ = SetWindowPos(self.hit, Some(HWND_TOPMOST), layout.x + (layout.w - w) / 2, layout.y, w, h, SWP_NOACTIVATE);
            shape_region(self.hit, (0, w, h), px(body.r));
            if !COVERED.load(Relaxed) {
                let _ = ShowWindow(self.hit, SW_SHOWNOACTIVATE);
            }
        }
    }

    pub fn hide_hit(&self) {
        // SAFETY: our own window.
        let _ = unsafe { ShowWindow(self.hit, SW_HIDE) };
    }

    pub fn hide_visual(&self) {
        set_visible(self.visual, false);
    }

    pub fn show_visual(&self) {
        // SAFETY: our own window.
        let _ = unsafe { ShowWindow(self.visual, SW_SHOWNOACTIVATE) };
    }
}

/// Cuts a window to a body `w` x `h` that starts `left` px from its edge, with round bottom corners.
pub fn shape_region(hwnd: HWND, (left, w, h): (i32, i32, i32), r: i32) {
    // SAFETY: GDI regions of our own; the window owns the last one after SetWindowRgn.
    unsafe {
        let shape = CreateRectRgn(0, 0, 0, 0);
        // The straight part is one rectangle; only the rows of the corners need their own.
        let straight = (h - r.max(0)).max(0);
        let top = CreateRectRgn(left, 0, left + w, straight);
        CombineRgn(Some(shape), Some(shape), Some(top), RGN_OR);
        let _ = DeleteObject(top.into());
        for row in straight..h {
            if let Some((l, rr)) = row_span(row, w, h, r) {
                let line = CreateRectRgn(left + l, row, left + rr, row + 1);
                CombineRgn(Some(shape), Some(shape), Some(line), RGN_OR);
                let _ = DeleteObject(line.into());
            }
        }
        SetWindowRgn(hwnd, Some(shape), true);
    }
}

/// The primary monitor: left, top, width in physical px and the scale.
pub fn monitor() -> Result<(i32, i32, i32, f32)> {
    // SAFETY: plain queries with valid out-structures.
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(monitor, &mut info).ok()?;
        let (mut dpi, mut dpi_y) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y)?;
        let area = info.rcMonitor;
        Ok((area.left, area.top, area.right - area.left, dpi as f32 / 96.0))
    }
}

/// The height of the primary monitor, logical px; infinite when it cannot be read.
pub fn screen_height() -> f32 {
    // SAFETY: a plain query.
    let px = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    match monitor() {
        Ok((.., scale)) if px > 0 => px as f32 / scale,
        _ => f32::INFINITY,
    }
}

/// Where a canvas of this logical size goes: the top edge of the primary monitor, its centre `offset` logical px
/// right of the screen centre.
pub fn place(offset: f32, canvas: (f32, f32)) -> Result<Layout> {
    let mut layout = placed(monitor()?, offset, canvas);
    if OFF_SCREEN.load(Relaxed) {
        layout.x += 20_000;
    }
    Ok(layout)
}

/// `place` on a given monitor.
pub fn placed((left, top, width, scale): (i32, i32, i32, f32), offset: f32, canvas: (f32, f32)) -> Layout {
    let px = |v: f32| (v * scale).round() as i32;
    let (w, h) = (px(canvas.0), px(canvas.1));
    let centre = left + width / 2 + px(offset);
    let x = (centre - w / 2).clamp(left, (left + width - w).max(left));
    Layout { x, y: top, w, h, scale, canvas_w: canvas.0 }
}

/// The Windows setting "Animation effects".
pub fn animations_on() -> bool {
    let mut on = BOOL::from(true);
    // SAFETY: a BOOL out-value.
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    read.is_err() || on.as_bool()
}

/// True over an Explorer window or the desktop: where a drag of files starts.
pub fn file_view_at((x, y): (i32, i32)) -> bool {
    let mut name = [0u16; 32];
    // SAFETY: queries of the window at a point, into our own buffer.
    let n = unsafe { GetClassNameW(GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT), &mut name) };
    file_view(&String::from_utf16_lossy(&name[..n.max(0) as usize]))
}

fn file_view(class: &str) -> bool {
    matches!(class, "CabinetWClass" | "ExploreWClass" | "Progman" | "WorkerW")
}

/// A mouse button is down now.
pub fn button_held() -> bool {
    // SAFETY: plain queries.
    any_held(|key| unsafe { GetAsyncKeyState(key) })
}

/// `state`: as GetAsyncKeyState, negative while the key is down.
fn any_held(state: impl Fn(i32) -> i16) -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2].iter().any(|k| state(i32::from(k.0)) < 0)
}

/// A modal dialog of this window is open (the converter's Browse): Windows disables the owner.
pub fn under_dialog(hwnd: HWND) -> bool {
    // SAFETY: a plain query.
    !unsafe { IsWindowEnabled(hwnd) }.as_bool()
}

/// None on the secure desktop.
pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    // SAFETY: a valid out-structure.
    unsafe { GetCursorPos(&mut p) }.ok().map(|()| (p.x, p.y))
}

fn point(lparam: LPARAM) -> (i32, i32) {
    (i32::from(lparam.0 as i16), i32::from((lparam.0 >> 16) as i16))
}

/// True for a mouse report with a button that went down.
fn button_down(lparam: LPARAM) -> bool {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: a buffer of the size we give; a mouse report fits it.
    unsafe {
        let n = GetRawInputData(HRAWINPUT(lparam.0 as *mut _), RID_INPUT, Some((&raw mut raw).cast()), &mut size, size_of::<RAWINPUTHEADER>() as u32);
        // RI_MOUSE_BUTTON_1_DOWN, _2_DOWN and _3_DOWN (left, right, middle).
        n != u32::MAX && raw.header.dwType == RIM_TYPEMOUSE.0 && raw.data.mouse.Anonymous.Anonymous.usButtonFlags & 0b01_0101 != 0
    }
}

/// A point of this window in screen px.
fn on_screen(hwnd: HWND, (x, y): (i32, i32)) -> (i32, i32) {
    let mut p = POINT { x, y };
    // SAFETY: a valid point of our own window.
    let _ = unsafe { ClientToScreen(hwnd, &mut p) };
    (p.x, p.y)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY (all calls below): our own window, on its thread.
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // As in gesture.ts: a click is a release less than 10 px from the press.
        WM_LBUTTONDOWN => {
            let (x, y) = point(lparam);
            PRESS.set(Some((on_screen(hwnd, (x, y)), y, Instant::now())));
            unsafe { SetCapture(hwnd) };
            note!("pet down {:?}", point(lparam));
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            // Take the press first: ReleaseCapture sends WM_CAPTURECHANGED at once.
            let press = PRESS.take();
            let _ = unsafe { ReleaseCapture() };
            if let Some(((x0, y1), y0, at)) = press {
                let (x, y) = point(lparam);
                let limit = 10.0 * unsafe { GetDpiForWindow(hwnd) } as f64 / 96.0;
                // Screen points: a strip that comes or goes under a still mouse moves the window, not the mouse.
                let (sx, sy) = on_screen(hwnd, (x, y));
                let moved = f64::from(sx - x0).hypot(f64::from(sy - y1));
                note!("pet up moved={moved:.1}");
                // A click on the tucked line does nothing (gesture.ts).
                if TUCKED.load(Relaxed) {
                } else if crate::rules::tucks(logical(hwnd, y0), logical(hwnd, y), at.elapsed().as_secs_f64()) {
                    push(Ev::TuckDrag);
                } else if moved < limit {
                    push(Ev::PetClick(x, y));
                }
            }
            return LRESULT(0);
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => PRESS.set(None),
        // Windows sends it to the window under the cursor, also to one that never takes the focus.
        WM_MOUSEWHEEL => {
            let delta = (wparam.0 >> 16) as i16;
            if delta != 0 {
                push(Ev::Wheel(delta > 0));
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            // The cursor has moved by now; at WM_INPUT it may not have yet (island/hover.rs).
            push(Ev::Mouse);
            moved(hwnd, point(lparam));
        }
        WM_MOUSELEAVE => {
            OVER.set(false);
            push(Ev::Hover(false));
        }
        // The line can be taken and pulled.
        WM_SETCURSOR if TUCKED.load(Relaxed) => {
            // SAFETY: a system cursor.
            unsafe { SetCursor(LoadCursorW(None, IDC_HAND).ok()) };
            return LRESULT(1);
        }
        WM_INPUT => {
            push(Ev::Mouse);
            if button_down(lparam)
                && let Some((x, y)) = cursor_pos()
            {
                push(Ev::ButtonDown(x, y));
            }
        }
        WM_TICK => {
            // The clock only wakes the loop: the step after it draws.
            crate::clock::ticked();
            push(Ev::Tick);
            return LRESULT(0);
        }
        WM_TEST_CURSOR | WM_TEST_DOWN if TEST_MESSAGES.load(Relaxed) => {
            let (x, y) = point(lparam);
            push(if msg == WM_TEST_CURSOR { Ev::TestCursor(x, y) } else { Ev::ButtonDown(x, y) });
            return LRESULT(0);
        }
        WM_TEST_DUMP | WM_TEST_THEME | WM_TEST_DUMP_MOVE if TEST_MESSAGES.load(Relaxed) => {
            let n = wparam.0 as u32;
            push(match msg {
                WM_TEST_DUMP => Ev::Dump(n),
                WM_TEST_THEME => Ev::Theme(n as usize),
                _ => Ev::DumpMove(n),
            });
            return LRESULT(0);
        }
        WM_TEST_HOST if TEST_MESSAGES.load(Relaxed) => {
            if let Some(sig) = test_signal(wparam.0, point(lparam)) {
                push(Ev::Host(sig));
            }
            return LRESULT(0);
        }
        // One of the two windows is enough: the change is for the whole system.
        WM_SETTINGCHANGE if wparam.0 as u32 == SPI_SETCLIENTAREAANIMATION.0 => push(Ev::SystemChanged),
        WM_SETTINGCHANGE if wparam.0 as u32 == SPI_SETDESKWALLPAPER.0 => push(Ev::Core("wallpaper-check".into(), serde_json::Value::Null)),
        WM_DPICHANGED | WM_DISPLAYCHANGE => {
            push(Ev::Relayout);
            return LRESULT(0);
        }
        WM_CLOSE => {
            push(Ev::Quit);
            return LRESULT(0);
        }
        // Yes, at once: nothing here may make Windows wait.
        WM_QUERYENDSESSION => return LRESULT(1),
        // The session ends now: the event loop may get no more turns, and ISLAND may be borrowed. No Ev, no ISLAND.
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                crate::backend::end_session();
            }
            return LRESULT(0);
        }
        _ => {}
    }
    // The arguments Windows gave us (WM_INPUT needs this call for cleanup).
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_shutdown_question_is_answered_and_a_cancelled_one_changes_nothing() {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION};
        // SAFETY: these messages touch no window.
        let send = |msg| unsafe { super::wndproc(HWND::default(), msg, WPARAM(0), LPARAM(0)) }.0;
        assert_eq!(send(WM_QUERYENDSESSION), 1);
        assert_eq!(send(WM_ENDSESSION), 0);
    }

    #[test]
    fn a_button_is_held_when_one_of_the_five_is_down_now() {
        // 1, 2, 4, 5, 6: left, right, middle and the two side buttons.
        for down in [1, 2, 4, 5, 6] {
            assert!(super::any_held(|key| if key == down { i16::MIN } else { 0 }), "{down}");
        }
        // "Pressed since the last call" (bit 0) is not held; neither is a key of the keyboard.
        assert!(!super::any_held(|_| 1));
        assert!(!super::any_held(|key| if key == 0x20 { i16::MIN } else { 0 }));
    }

    #[test]
    fn explorer_and_the_desktop_are_places_to_pick_a_file() {
        assert!(super::file_view("CabinetWClass") && super::file_view("WorkerW"));
        assert!(!super::file_view("Chrome_WidgetWin_1") && !super::file_view("Shell_TrayWnd") && !super::file_view(""));
    }
}
