//! Ctrl+Alt+N and Ctrl+Alt+T: the window must take the keyboard to type, so Mimi remembers the window the owner
//! was in and gives the keyboard back when the note is done. Moved from the Tauri app.
//! The host checks [`crate::hotkey::gate`] first, then calls these on the thread that owns the window.

use std::sync::atomic::{AtomicUsize, Ordering};
use w62::Win32::Foundation::HWND;
use w62::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use w62::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow};

/// The window that had the keyboard before the hotkey (0 = none).
static PREV: AtomicUsize = AtomicUsize::new(0);

/// The window calls, so that tests never move the keyboard.
trait Desk {
    fn foreground(&self) -> usize;
    fn exists(&self, h: usize) -> bool;
    fn take(&self, own: usize);
    fn give(&self, h: usize);
}

struct Win;
impl Desk for Win {
    fn foreground(&self) -> usize {
        // SAFETY: plain query.
        unsafe { GetForegroundWindow() }.0 as usize
    }
    fn exists(&self, h: usize) -> bool {
        // SAFETY: Windows checks the handle.
        unsafe { IsWindow(Some(HWND(h as _))) }.as_bool()
    }
    /// Windows lets only the foreground process take the keyboard. Joining the input queue of the current
    /// foreground window for one call is the usual way for a hotkey to get it.
    fn take(&self, own: usize) {
        // SAFETY: plain Win32 calls; handles are only passed back to Windows, which checks them.
        unsafe {
            let (me, fg) = (HWND(own as _), GetForegroundWindow());
            if fg == me {
                return;
            }
            let (theirs, ours) = (GetWindowThreadProcessId(fg, None), GetCurrentThreadId());
            let joined = theirs != 0 && theirs != ours && AttachThreadInput(ours, theirs, true).as_bool();
            let _ = SetForegroundWindow(me);
            if joined {
                let _ = AttachThreadInput(ours, theirs, false);
            }
        }
    }
    fn give(&self, h: usize) {
        // SAFETY: Windows checks the handle.
        let _ = unsafe { SetForegroundWindow(HWND(h as _)) };
    }
}

fn grab_with(desk: &impl Desk, own: usize) {
    let fg = desk.foreground();
    if fg != 0 && fg != own {
        PREV.store(fg, Ordering::SeqCst);
    }
    desk.take(own);
}

fn release_with(desk: &impl Desk, own: usize) {
    let prev = PREV.swap(0, Ordering::SeqCst);
    // Only if the owner did not switch windows meanwhile.
    if prev != 0 && desk.foreground() == own && desk.exists(prev) {
        desk.give(prev);
    }
}

/// Remembers the current window and takes the keyboard for `own`. Then set the focus inside the window.
pub fn grab(own: isize) {
    grab_with(&Win, own as usize);
}

/// The note is done (or cancelled): the keyboard goes back.
pub fn release(own: isize) {
    release_with(&Win, own as usize);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct Fake {
        fg: Cell<usize>,
        given: RefCell<Vec<usize>>,
    }
    impl Desk for Fake {
        fn foreground(&self) -> usize {
            self.fg.get()
        }
        fn exists(&self, h: usize) -> bool {
            h != 99
        }
        fn take(&self, own: usize) {
            self.fg.set(own);
        }
        fn give(&self, h: usize) {
            self.given.borrow_mut().push(h);
        }
    }

    #[test]
    fn the_keyboard_goes_back_only_to_a_live_window_and_only_from_mimi() {
        let d = Fake::default();
        d.fg.set(5);
        grab_with(&d, 1);
        grab_with(&d, 1); // Mimi is in front already: the remembered window stays
        release_with(&d, 1);
        release_with(&d, 1);
        assert_eq!(*d.given.borrow(), [5], "once");
        d.fg.set(6);
        grab_with(&d, 1);
        d.fg.set(7); // the owner switched
        release_with(&d, 1);
        d.fg.set(99);
        grab_with(&d, 1);
        release_with(&d, 1);
        assert_eq!(*d.given.borrow(), [5]);
    }
}
