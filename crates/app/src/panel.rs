//! The panel: a borderless, transparent Slint window that shows the content only. The pet window under it draws the
//! body and the face, closed and open, so nothing is handed over between two windows. It lives only while a panel is
//! open: a new window never takes the focus on show, and its memory goes away on close.

use crate::events::{Ev, push};
use crate::log::note;
use crate::motion::{Perch, Shape};
use crate::panels::PANELS;
use crate::skin;
use crate::theme::Theme;
use crate::{Act, K, Nav, PanelWindow, Reveal, Sections, Skin, Tr, Trace};
use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
use slint::winit_030::winit::window::WindowAttributes;
use slint::{ComponentHandle, PhysicalPosition, PlatformError};
use std::cell::Cell;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetForegroundWindow, GetWindowLongPtrW, IsWindow, STYLESTRUCT, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCACTIVATE, WM_NCDESTROY, WM_STYLECHANGING, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU, WS_THICKFRAME,
};
use windows::core::BOOL;

/// winit gives every window a caption and only hides it. Under our window region Windows can paint it over the content.
const FRAME: u32 = WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0 | WS_THICKFRAME.0;

/// The window in logical px: as wide as a panel and as tall as the tallest one. Its region is the body.
pub const WIDTH: f32 = 470.0;

thread_local! {
    static OWNER: Cell<isize> = const { Cell::new(0) };
    /// The panel window, known from its first draw.
    static HWND_NOW: Cell<isize> = const { Cell::new(0) };
    /// Who had the focus before the panel took it.
    static BEFORE: Cell<isize> = const { Cell::new(0) };
}

/// Every new panel window is owned by the pet window, so it stays above it.
pub fn set_owner(hwnd: HWND) {
    OWNER.set(hwnd.0 as isize);
}

pub fn attributes(a: WindowAttributes) -> WindowAttributes {
    a.with_active(false).with_skip_taskbar(true).with_transparent(true).with_class_name("MimiNativeDevPanel").with_owner_window(OWNER.get())
}

pub fn hwnd() -> Option<HWND> {
    let h = HWND_NOW.get();
    (h != 0).then_some(HWND(h as *mut _))
}

/// Called before each draw of the panel window; the first one for a window sets it up.
pub fn drawing(window: HWND) {
    if HWND_NOW.replace(window.0 as isize) != window.0 as isize {
        // DWM fades out a window that goes away: the content would float outside the shrinking body.
        let off = BOOL::from(true);
        // SAFETY: our own window, on its thread; the value lives for the call.
        unsafe {
            frameless(window);
            let _ = DwmSetWindowAttribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, (&raw const off).cast(), size_of::<BOOL>() as u32);
        }
    }
}

/// Takes the frame styles off the window and keeps them off: the subclass clears them when winit writes them again.
fn frameless(window: HWND) {
    // SAFETY: our own window, on its thread.
    unsafe {
        let _ = SetWindowSubclass(window, Some(subclass), 1, 0);
        let style = GetWindowLongPtrW(window, GWL_STYLE);
        SetWindowLongPtrW(window, GWL_STYLE, style & !(FRAME as isize));
        let _ = SetWindowPos(window, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// A click activates the panel (for keyboard use and text entry): remember who had the focus before.
unsafe extern "system" fn subclass(hwnd: HWND, msg: u32, wparam: WPARAM, mut lparam: LPARAM, _: usize, _: usize) -> LRESULT {
    // SAFETY: the arguments Windows gave us.
    unsafe {
        if msg == WM_MOUSEACTIVATE {
            let now = GetForegroundWindow();
            if now != hwnd {
                BEFORE.set(now.0 as isize);
            }
        }
        if msg == WM_STYLECHANGING && wparam.0 as i32 == GWL_STYLE.0 {
            (*(lparam.0 as *mut STYLESTRUCT)).styleNew &= !FRAME;
        }
        // DefWindowProc draws a caption over the content when the window becomes active or inactive, also with no
        // caption style. -1: the state changes and nothing is drawn. winit still gets the message, for the focus.
        if msg == WM_NCACTIVATE {
            lparam = LPARAM(-1);
        }
        // After the cursor has moved, unlike raw input: the pointer may go off or come back with one move.
        if msg == WM_MOUSEMOVE || msg == WM_MOUSELEAVE {
            push(Ev::Mouse);
        }
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(subclass), 1);
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}

pub struct Panel {
    pub ui: PanelWindow,
}

impl Panel {
    pub fn new(at: (i32, i32), theme: &Theme) -> Result<Self, PlatformError> {
        HWND_NOW.set(0);
        BEFORE.set(0);
        let ui = PanelWindow::new()?;
        theme.fill(&ui.global::<K>());
        skin::use_theme(theme);
        let weak = ui.as_weak();
        ui.global::<Skin>().on_lamp(move |w, h, _| weak.upgrade().map_or_else(Default::default, |ui| skin::image(w, h, ui.window().scale_factor())));
        let act = ui.global::<Act>();
        act.on_back(|| push(Ev::Back));
        // False: there is no such panel (yet).
        act.on_open(|name| {
            let there = crate::panels::index(&name).is_some();
            if there {
                push(Ev::Open(name.into()));
            }
            there
        });
        act.on_empty_click(|| push(Ev::EmptyClick));
        act.on_face_click(|| push(Ev::FaceClick));
        let weak = ui.as_weak();
        act.on_esc(move || push(Ev::Esc(weak.upgrade().is_some_and(|ui| ui.global::<Nav>().get_in_field()))));
        ui.global::<Trace>().on_note(|what| {
            note!("ui {what}");
            // Not "down face": the face is no control, and a drag may start on it.
            if what.starts_with("down ") && what != "down face" {
                push(Ev::ControlPress);
            }
        });
        // Alt+F4 closes the panel; the island drops the window.
        ui.window().on_close_requested(|| {
            push(Ev::Dismiss);
            slint::CloseRequestResponse::KeepWindowShown
        });
        PANELS.iter().for_each(|p| (p.def.wire)(&ui));
        ui.window().set_position(PhysicalPosition::new(at.0, at.1));
        Ok(Self { ui })
    }

    /// The language of the words: 0 EN, 1 RU, 2 AZ.
    pub fn set_lang(&self, words: i32) {
        self.ui.global::<Tr>().set_lang(words);
    }

    /// Reduced motion.
    pub fn set_calm(&self, calm: bool) {
        self.ui.global::<Reveal>().set_calm(calm);
    }

    /// Her face now: the section row keeps clear of it.
    pub fn face(&self, perch: Perch) {
        let row = self.ui.global::<Sections>();
        row.set_face_at(perch.seat.x);
        row.set_face_on(perch.on);
    }

    /// The content: ms since there is room for it, and the opacity of the whole.
    pub fn reveal(&self, t: f32, fade: f32) {
        let reveal = self.ui.global::<Reveal>();
        reveal.set_t(t);
        reveal.set_fade(fade);
    }

    pub fn set_theme(&self, theme: &Theme) {
        theme.fill(&self.ui.global::<K>());
        skin::use_theme(theme);
        let skin = self.ui.global::<Skin>();
        skin.set_generation(skin.get_generation() + 1);
    }

    /// Content is cut to the body as it is now. The software renderer cuts with straight edges only, so the cut stays
    /// inside the round corners (0.3 of the radius; a panel keeps its content further from the edge than that).
    pub fn clip(&self, body: Shape) {
        let inset = 0.3 * body.r;
        self.ui.set_clip_w(body.w - 2.0 * inset);
        self.ui.set_clip_h(body.h - inset);
    }

    /// Takes clicks on this body only.
    pub fn region(&self, body: Shape) {
        if let Some(window) = hwnd() {
            let s = self.ui.window().scale_factor();
            let px = |v: f32| (v * s).round() as i32;
            crate::win::shape_region(window, ((px(WIDTH) - px(body.w)) / 2, px(body.w), px(body.h)), px(body.r));
        }
    }

    /// Gives the focus back, but only when the panel still has it: a user who moved on keeps their window.
    pub fn give_focus_back(&self) {
        let before = HWND(BEFORE.replace(0) as *mut _);
        // SAFETY: plain queries and a focus change.
        unsafe {
            if hwnd().is_some_and(|h| GetForegroundWindow() == h) && !before.is_invalid() && IsWindow(Some(before)).as_bool() {
                let back = SetForegroundWindow(before).as_bool();
                note!("focus back ok={back}");
            }
        }
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        let _ = self.ui.hide();
        HWND_NOW.set(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, GetClientRect, GetWindowRect, SendMessageW, WINDOW_EX_STYLE, WS_POPUP};
    use windows::core::w;

    /// Under the panel's subclass: keeps what DefWindowProc would get with WM_NCACTIVATE.
    unsafe extern "system" fn record(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _: usize, seen: usize) -> LRESULT {
        // SAFETY: `seen` is the list of the test below, which outlives the window.
        unsafe {
            if msg == WM_NCACTIVATE {
                (*(seen as *mut Vec<(usize, isize)>)).push((wparam.0, lparam.0));
            }
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
    }

    #[test]
    fn activation_passes_on_with_no_repaint_of_a_caption() {
        let mut seen = Vec::<(usize, isize)>::new();
        // SAFETY: a window of our own that is never shown; `seen` outlives it.
        unsafe {
            let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            // Set first, so it is called last.
            let _ = SetWindowSubclass(window, Some(record), 2, (&raw mut seen) as usize);
            frameless(window);
            SendMessageW(window, WM_NCACTIVATE, Some(WPARAM(1)), Some(LPARAM(0)));
            SendMessageW(window, WM_NCACTIVATE, Some(WPARAM(0)), Some(LPARAM(0)));
            DestroyWindow(window).unwrap();
        }
        assert_eq!(seen, [(1, -1), (0, -1)]);
    }

    #[test]
    fn the_frame_styles_go_and_stay_gone() {
        let framed = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME;
        // SAFETY: a window of our own that is never shown, with valid out-structures.
        unsafe {
            let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), framed, 10, 20, 300, 200, None, None, None, None).unwrap();
            let style = || GetWindowLongPtrW(window, GWL_STYLE) as u32;
            let rect = || {
                let mut r = RECT::default();
                GetWindowRect(window, &mut r).unwrap();
                r
            };
            let before = rect();
            assert_eq!(style() & FRAME, FRAME);

            frameless(window);
            assert_eq!(style() & FRAME, 0);
            SetWindowLongPtrW(window, GWL_STYLE, framed.0 as isize);
            assert_eq!(style() & FRAME, 0, "written again");

            let mut client = RECT::default();
            GetClientRect(window, &mut client).unwrap();
            assert_eq!(rect(), before);
            assert_eq!((client.right, client.bottom), (before.right - before.left, before.bottom - before.top));
            DestroyWindow(window).unwrap();
        }
    }
}
