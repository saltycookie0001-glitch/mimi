//! Watches Windows: says when a full-screen app (game, video, slides) covers Mimi's monitor, and when it is gone.
//! The host hides and shows its windows with [`set_visible`] (a raw ShowWindow, so no window library keeps a flag
//! that would undo it). The test itself is `mimi_core::system::fullscreen_now`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use w62::Win32::Foundation::HWND;
use w62::Win32::UI::WindowsAndMessaging::{IsWindowVisible, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindowAsync};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cover {
    /// A full-screen app is in front: hide every Mimi window.
    Hide,
    /// None is, and Mimi is hidden: show her again.
    Show,
}

/// Hide a visible window while a full-screen app is in front; show a hidden one when none is.
/// "Hide" once per cover: a window that refuses to hide must not repeat the event.
fn step(full: bool, visible: bool, hid: &mut bool) -> Option<Cover> {
    match (full, visible) {
        (true, true) if !*hid => {
            *hid = true;
            Some(Cover::Hide)
        }
        (true, true) => None,
        (false, false) => {
            *hid = false;
            Some(Cover::Show)
        }
        _ => {
            *hid = false;
            None
        }
    }
}

/// The watcher thread. Dropping it stops it.
pub struct Watch(Arc<AtomicBool>);

impl Drop for Watch {
    fn drop(&mut self) {
        self.0.store(true, SeqCst);
    }
}

/// Looks twice a second. `own` is the window that shows Mimi's body (its real visibility is compared, so a show that
/// Windows lost behind the lock screen is sent again). `on` runs on the watcher thread and must only queue.
/// Also pauses the calendar dialog's clipboard reading when Mimi hides.
pub fn watch(own: isize, on: impl Fn(Cover) + Send + 'static) -> Watch {
    mimi_core::system::set_window(own as usize);
    let stop = Arc::new(AtomicBool::new(false));
    let end = stop.clone();
    std::thread::spawn(move || {
        let mut hid = false;
        while !end.load(SeqCst) {
            std::thread::sleep(Duration::from_millis(500));
            // A ringing alarm must be seen, even over a full-screen video or game.
            let full = !mimi_core::alarms::RINGING.load(SeqCst) && mimi_core::system::fullscreen_now();
            // SAFETY: a plain query; a dead handle reads as not visible.
            let visible = unsafe { IsWindowVisible(HWND(own as _)) }.as_bool();
            if let Some(c) = step(full, visible, &mut hid) {
                if c == Cover::Hide {
                    mimi_core::calendar::watch::pause(); // the dialog is out of sight: stop reading the clipboard
                }
                on(c);
            }
        }
    });
    Watch(stop)
}

/// Shows (without taking the keyboard) or hides a window of the host. Does not wait for the window's thread.
pub fn set_visible(hwnd: isize, show: bool) {
    // SAFETY: a dead handle only fails.
    let _ = unsafe { ShowWindowAsync(HWND(hwnd as _), if show { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hide_once_show_until_it_is_back() {
        let mut hid = false;
        assert_eq!(step(false, true, &mut hid), None);
        assert_eq!(step(true, true, &mut hid), Some(Cover::Hide));
        assert_eq!(step(true, true, &mut hid), None, "a window that refuses to hide");
        assert_eq!(step(true, false, &mut hid), None);
        assert_eq!(step(false, false, &mut hid), Some(Cover::Show));
        assert_eq!(step(false, false, &mut hid), Some(Cover::Show), "a lost show is sent again");
        assert_eq!(step(false, true, &mut hid), None);
    }

    #[test]
    fn she_hides_again_when_a_ring_ends_under_the_same_cover() {
        let mut hid = false;
        assert_eq!(step(true, true, &mut hid), Some(Cover::Hide));
        // A ring reads as "not full": she shows, and the flag resets once she is visible.
        assert_eq!(step(false, false, &mut hid), Some(Cover::Show));
        assert_eq!(step(false, true, &mut hid), None);
        assert_eq!(step(true, true, &mut hid), Some(Cover::Hide));
    }
}
