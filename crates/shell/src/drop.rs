//! File drops on Mimi (the converter's "Drop it on me").
//! Moved from the Tauri app. Mimi registers her own target (winit's is taken off first) on the window and every
//! child window, and tells the host: enter | over | leave | drop, with the paths.
use std::{
    cell::Cell,
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    ptr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use w62::Win32::Foundation::{HWND, LPARAM, POINTL};
use w62::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use w62::Win32::System::Ole::{CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop};
use w62::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use w62::Win32::UI::Shell::{DragQueryFileW, HDROP};
use w62::Win32::UI::WindowsAndMessaging::EnumChildWindows;
use w62::core::{BOOL, Ref, Result, implement};

/// The paths of the last drop on Mimi. The phone transfer (beam_start's `dropped`) sends only a file that was dropped here.
static LAST: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn was_dropped(path: &str) -> bool {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| p == path)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drag {
    /// A drag with files came over Mimi.
    Enter(Vec<String>),
    /// It is still there (at most every 300 ms).
    Over,
    Leave,
    Drop(Vec<String>),
}

/// Runs inside the drag (on the window's thread): it must only queue.
pub type OnDrag = Arc<dyn Fn(Drag) + Send + Sync>;

#[implement(IDropTarget)]
struct Target {
    on: OnDrag,
    files: Cell<bool>, // the drag carries files (other drags, like text, are refused)
    last_over: Cell<Option<Instant>>,
}

impl Target {
    /// COPY when the drag has files and the source permits a copy; never MOVE (Explorer would delete the original).
    fn effect(&self, allowed: DROPEFFECT) -> DROPEFFECT {
        if self.files.get() && (allowed & DROPEFFECT_COPY) == DROPEFFECT_COPY { DROPEFFECT_COPY } else { DROPEFFECT_NONE }
    }
    fn send(&self, drag: Drag) {
        (self.on)(drag);
    }
}

/// The file-system paths in a drag (CF_HDROP).
// ponytail: CF_HDROP only; Explorer cannot build it for paths of 260+ characters. Upgrade: the shell item array, like wry.
fn paths(data: Ref<'_, IDataObject>) -> Vec<String> {
    let Some(data) = data.as_ref() else { return Vec::new() };
    let fmt = FORMATETC { cfFormat: CF_HDROP.0, ptd: ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    let Ok(mut medium) = (unsafe { data.GetData(&fmt) }) else { return Vec::new() };
    let hdrop = HDROP(unsafe { medium.u.hGlobal.0 } as _);
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
    let out = (0..count)
        .map(|i| {
            let len = unsafe { DragQueryFileW(hdrop, i, None) } as usize;
            let mut buf = vec![0u16; len + 1];
            unsafe { DragQueryFileW(hdrop, i, Some(&mut buf)) };
            OsString::from_wide(&buf[..len]).to_string_lossy().into_owned()
        })
        .collect();
    unsafe { ReleaseStgMedium(&mut medium) };
    out
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<'_, IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let p = paths(data);
        self.files.set(!p.is_empty());
        if !p.is_empty() {
            self.send(Drag::Enter(p));
        }
        unsafe { *effect = self.effect(*effect) };
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // At most every 300 ms: the page only needs to know that the drag is still there.
        let due = self.last_over.get().is_none_or(|t| t.elapsed() >= Duration::from_millis(300));
        if self.files.get() && due {
            self.last_over.set(Some(Instant::now()));
            self.send(Drag::Over);
        }
        unsafe { *effect = self.effect(*effect) };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if self.files.replace(false) {
            self.send(Drag::Leave);
        }
        Ok(())
    }

    fn Drop(&self, data: Ref<'_, IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // COPY: the source (Explorer) must never delete or move the original file.
        unsafe { *effect = self.effect(*effect) };
        if self.files.replace(false) {
            let dropped = paths(data);
            *LAST.lock().unwrap_or_else(|e| e.into_inner()) = dropped.clone();
            self.send(Drag::Drop(dropped));
        }
        Ok(())
    }
}

unsafe extern "system" fn collect(h: HWND, list: LPARAM) -> BOOL {
    unsafe { (*(list.0 as *mut Vec<HWND>)).push(h) };
    true.into()
}

/// Puts Mimi's drop target on the window and every child window; returns how many took it. Safe to call again.
/// Call it on the window's own thread (OLE drop targets need that STA thread).
pub fn attach(hwnd: isize, on: OnDrag) -> usize {
    let top = HWND(hwnd as _);
    let mut windows: Vec<HWND> = vec![top];
    // SAFETY: `windows` lives through the enumeration that fills it.
    unsafe {
        let _ = OleInitialize(None); // already done by winit: then this only counts
        let _ = EnumChildWindows(Some(top), Some(collect), LPARAM(&mut windows as *mut Vec<HWND> as isize));
    }
    let mut taken = 0;
    for h in windows {
        let target: IDropTarget = Target { on: on.clone(), files: Cell::new(false), last_over: Cell::new(None) }.into();
        // SAFETY: OLE keeps its own reference to the target.
        unsafe {
            let _ = RevokeDragDrop(h); // winit's target, or ours from an earlier call
            match RegisterDragDrop(h, &target) {
                Ok(()) => taken += 1,
                Err(_e) => {
                    #[cfg(debug_assertions)]
                    eprintln!("mimi: RegisterDragDrop failed on {h:?}: {_e}");
                }
            }
        }
    }
    taken
}

#[cfg(test)]
mod tests;
