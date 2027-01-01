//! The "open a file" dialog for `convert::convert_browse`:
//! `convert_browse(|title| dialog::pick_file(title, Some(hwnd)))`.

use mimi_core::alarms::RINGING;
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use w62::Win32::Foundation::{HWND, LPARAM, WPARAM};
use w62::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use w62::Win32::System::Threading::GetCurrentThreadId;
use w62::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use w62::Win32::UI::Shell::{FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
use w62::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, GetClassNameW, IsWindowVisible, KillTimer, PostMessageW, SetTimer, WM_CLOSE};
use w62::core::{BOOL, HSTRING};

/// The dialog, set up but not shown. The thread has COM.
fn make(title: &str) -> w62::core::Result<IFileOpenDialog> {
    // SAFETY: plain COM calls on a new dialog.
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        d.SetTitle(&HSTRING::from(title))?;
        d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)?;
        Ok(d)
    }
}

/// Closes the dialog while an alarm rings, as if cancelled: Windows disables its owner, so Snooze and Stop would take
/// no clicks, and the dialog lies over them.
unsafe extern "system" fn yield_to_ring(_: HWND, _: u32, _: usize, _: u32) {
    if RINGING.load(SeqCst) {
        // SAFETY: the windows of this thread only.
        let _ = unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(close_dialog), LPARAM(0)) };
    }
}

/// Only the dialog that takes input: one with a box over it follows at a later tick.
unsafe extern "system" fn close_dialog(window: HWND, _: LPARAM) -> BOOL {
    let mut class = [0u16; 8];
    // SAFETY: queries of a window of this thread, into our own buffer, and a posted message.
    unsafe {
        let n = GetClassNameW(window, &mut class).max(0) as usize;
        if String::from_utf16_lossy(&class[..n]) == "#32770" && IsWindowVisible(window).as_bool() && IsWindowEnabled(window).as_bool() {
            let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    true.into()
}

fn show(title: &str, owner: Option<isize>) -> Option<PathBuf> {
    let d = make(title).ok()?;
    // SAFETY: the dialog made above; the returned name is freed once.
    unsafe {
        // A thread timer: the dialog's message loop runs it, also when the window comes up after the ring began.
        let timer = SetTimer(None, 0, 100, Some(yield_to_ring));
        let shown = d.Show(owner.map(|h| HWND(h as _)));
        let _ = KillTimer(None, timer);
        shown.ok()?; // an error also means "cancelled"
        let name = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0.cast()));
        path.map(PathBuf::from)
    }
}

/// Shows the dialog and waits. Call it on a worker thread, never on the window's thread.
/// It runs on a thread of its own with the COM mode the dialog needs.
pub fn pick_file(title: &str, owner: Option<isize>) -> Option<PathBuf> {
    let title = title.to_string();
    std::thread::spawn(move || {
        // SAFETY: COM for this new thread, closed before it ends.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
            let picked = show(&title, owner);
            CoUninitialize();
            picked
        }
    })
    .join()
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dialog_can_be_made() {
        // SAFETY: COM for this test thread; the dialog is never shown.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
        let d = make("Feed Mimi a file").unwrap();
        // SAFETY: plain query.
        let options = unsafe { d.GetOptions() }.unwrap();
        assert!(options.contains(FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM));
    }
}
