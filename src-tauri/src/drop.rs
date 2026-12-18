//! File drops on Mimi (the converter's "Drop it on me").
//! wry registers its drop target only on the webview windows that exist when the webview is made.
//! WebView2 makes the window under the cursor (Chrome_RenderWidgetHostHWND) later, so Windows never
//! delivered a drop to Mimi (found 2026-12-16 with GetProp "OleDropTargetInterface").
//! Mimi registers its own target on every webview child window after the page loads,
//! and sends "file-drag" events: { kind: enter | over | leave | drop, paths }.
use std::{cell::Cell, ffi::OsString, os::windows::ffi::OsStringExt, ptr, sync::Mutex, time::{Duration, Instant}};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use w62::core::{implement, Ref, Result, BOOL};
use w62::Win32::Foundation::{HWND, LPARAM, POINTL};
use w62::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use w62::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop, CF_HDROP, DROPEFFECT,
    DROPEFFECT_COPY, DROPEFFECT_NONE,
};
use w62::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use w62::Win32::UI::Shell::{DragQueryFileW, HDROP};
use w62::Win32::UI::WindowsAndMessaging::EnumChildWindows;

/// The paths of the last drop on Mimi. The phone transfer (shelf/beam/cmd.rs) sends only a file that was dropped here,
/// so a script in the page cannot ask Mimi to publish any other file.
static LAST: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn was_dropped(path: &str) -> bool {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| p == path)
}

#[derive(Clone, Serialize)]
struct Drag {
    kind: &'static str,
    paths: Vec<String>,
}

#[implement(IDropTarget)]
struct Target {
    app: AppHandle,
    files: Cell<bool>, // the drag carries files (other drags, like text, are refused)
    last_over: Cell<Option<Instant>>,
}

impl Target {
    /// COPY when the drag has files and the source permits a copy; never MOVE (Explorer would delete the original).
    fn effect(&self, allowed: DROPEFFECT) -> DROPEFFECT {
        if self.files.get() && (allowed & DROPEFFECT_COPY) == DROPEFFECT_COPY { DROPEFFECT_COPY } else { DROPEFFECT_NONE }
    }
    fn send(&self, kind: &'static str, paths: Vec<String>) {
        let _ = self.app.emit("file-drag", Drag { kind, paths });
    }
}

/// The file-system paths in a drag (CF_HDROP).
// ponytail: CF_HDROP only; Explorer cannot build it for paths of 260+ characters. Upgrade: the shell item array, like wry.
fn paths(data: Ref<'_, IDataObject>) -> Vec<String> {
    let Some(data) = data.as_ref() else { return Vec::new() };
    let fmt = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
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
            self.send("enter", p);
        }
        unsafe { *effect = self.effect(*effect) };
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // At most every 300 ms: the page only needs to know that the drag is still there.
        let due = self.last_over.get().is_none_or(|t| t.elapsed() >= Duration::from_millis(300));
        if self.files.get() && due {
            self.last_over.set(Some(Instant::now()));
            self.send("over", Vec::new());
        }
        unsafe { *effect = self.effect(*effect) };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if self.files.replace(false) {
            self.send("leave", Vec::new());
        }
        Ok(())
    }

    fn Drop(&self, data: Ref<'_, IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // COPY: the source (Explorer) must never delete or move the original file.
        unsafe { *effect = self.effect(*effect) };
        if self.files.replace(false) {
            let dropped = paths(data);
            *LAST.lock().unwrap_or_else(|e| e.into_inner()) = dropped.clone();
            self.send("drop", dropped);
        }
        Ok(())
    }
}

unsafe extern "system" fn collect(h: HWND, list: LPARAM) -> BOOL {
    unsafe { (*(list.0 as *mut Vec<HWND>)).push(h) };
    true.into()
}

/// Puts Mimi's drop target on every child window of the main webview window. Safe to call again.
#[tauri::command]
pub fn drop_attach(app: AppHandle) {
    let Some(win) = app.get_webview_window("main") else { return };
    let Ok(top) = win.hwnd() else { return };
    let top = top.0 as isize; // a plain number: a raw handle cannot cross threads
    let handle = app.clone();
    // OLE drop targets must be registered on the window's own (main, STA) thread.
    let _ = app.run_on_main_thread(move || {
        let mut kids: Vec<HWND> = Vec::new();
        unsafe {
            let _ = EnumChildWindows(Some(HWND(top as _)), Some(collect), LPARAM(&mut kids as *mut Vec<HWND> as isize));
        }
        for h in kids {
            let target: IDropTarget = Target { app: handle.clone(), files: Cell::new(false), last_over: Cell::new(None) }.into();
            unsafe {
                let _ = RevokeDragDrop(h); // wry's target, or ours from an earlier call
                // OLE keeps its own reference. A failure here means drops stop again: say so in dev builds.
                if let Err(_e) = RegisterDragDrop(h, &target) {
                    #[cfg(debug_assertions)]
                    eprintln!("drop_attach: RegisterDragDrop failed on {h:?}: {_e}");
                }
            }
        }
    });
}
