//! The "open a file" dialog for `convert::convert_browse`:
//! `convert_browse(|title| dialog::pick_file(title, Some(hwnd)))`.

use std::path::PathBuf;
use w62::Win32::Foundation::HWND;
use w62::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use w62::Win32::UI::Shell::{FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
use w62::core::HSTRING;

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

fn show(title: &str, owner: Option<isize>) -> Option<PathBuf> {
    let d = make(title).ok()?;
    // SAFETY: the dialog made above; the returned name is freed once.
    unsafe {
        d.Show(owner.map(|h| HWND(h as _))).ok()?; // an error also means "cancelled"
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
