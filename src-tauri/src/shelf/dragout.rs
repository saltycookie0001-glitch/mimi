//! Drag a shelf picture out of Mimi into any program (Explorer, Paint, a browser, chat apps).
//! HTML5 drag cannot hand a real file to another program and Tauri has no drag-out API, so this
//! starts a native OLE drag with the shell's own data object (CF_HDROP + shell ID list).
//! The effect is COPY only: the shelf copy is never moved or deleted by the target.

use std::path::{Path, PathBuf};
use tauri::AppHandle;
use w62::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, S_OK};
use w62::Win32::System::Com::IDataObject;
use w62::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DoDragDrop, IDropSource, IDropSource_Impl};
use w62::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use w62::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use w62::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName};
use w62::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
use w62::core::{BOOL, HRESULT, HSTRING, implement};

#[implement(IDropSource)]
struct Src;

#[allow(non_snake_case)]
impl IDropSource_Impl for Src_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if (keys.0 & MK_LBUTTON.0) == 0 {
            // Button released: drop here.
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// True while the primary mouse button is held.
fn primary_down() -> bool {
    let vk = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
    let state = unsafe { GetAsyncKeyState(i32::from(vk.0)) };
    state < 0
}

fn drag(path: &Path) -> Result<(), String> {
    // DoDragDrop waits for a mouse message before it looks at the button: with the button already
    // up it would block the UI thread until the next click. So start only while it is held.
    if !primary_down() {
        return Ok(());
    }
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).map_err(|e| e.to_string())?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject).map_err(|e| e.to_string())?;
        let src: IDropSource = Src.into();
        let mut effect = DROPEFFECT(0);
        // S_OK, DRAGDROP_S_DROP and DRAGDROP_S_CANCEL are all fine here; only a real failure matters.
        let hr = DoDragDrop(&data, &src, DROPEFFECT_COPY, &mut effect);
        if hr.is_err() {
            return Err(format!("Drag failed: {hr:?}"));
        }
    }
    Ok(())
}

/// Starts the drag on the main (STA) thread; returns when the drag ends.
pub async fn start(app: &AppHandle, path: PathBuf) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(drag(&path));
    })
    .map_err(|e| e.to_string())?;
    // Wait on a worker thread, never on the main thread that runs the drag.
    tauri::async_runtime::spawn_blocking(move || rx.recv().unwrap_or_else(|_| Err("Drag stopped.".into()))).await.map_err(|e| e.to_string())?
}
