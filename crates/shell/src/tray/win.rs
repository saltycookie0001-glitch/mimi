//! The Win32 half of the tray: a hidden window on its own thread and Shell_NotifyIconW.

use super::{Cmd, Icon, Item, Model, Shared, items, lock};
use std::cell::RefCell;
use std::sync::{Arc, Mutex, mpsc};
use w62::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use w62::Win32::System::LibraryLoader::GetModuleHandleW;
use w62::Win32::UI::Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFY_ICON_MESSAGE, NOTIFYICONDATAW, Shell_NotifyIconW};
use w62::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    HICON, HMENU, KillTimer, MF_CHECKED, MF_GRAYED, MF_STRING, MSG, MSGFLT_ALLOW, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, SetTimer, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP, WM_CANCELMODE, WM_CLOSE, WM_DESTROY, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use w62::core::{PCWSTR, w};

const WM_TRAY: u32 = WM_APP + 1;
/// Tries to add the icon again after a failed add (Explorer is busy at sign-in).
const RETRY: usize = 1;
const RETRY_MS: u32 = 2000;
/// The trial runs beside the installed Mimi, whose tip is "Mimi". The release says "Mimi" again.
const TIP: &str = "Mimi Rust trial";

/// The Shell_NotifyIconW call, so that tests never add a real icon.
pub type Notify = Arc<dyn Fn(NOTIFY_ICON_MESSAGE, &NOTIFYICONDATAW) -> bool + Send + Sync>;

struct State {
    notify: Notify,
    data: NOTIFYICONDATAW,
    taskbar_created: u32,
    model: Shared,
    lang: fn() -> &'static str,
    on: Box<dyn Fn(Cmd)>,
}

thread_local! {
    static STATE: RefCell<Option<std::rc::Rc<State>>> = const { RefCell::new(None) };
}

fn state() -> Option<std::rc::Rc<State>> {
    STATE.with(|s| s.borrow().clone())
}

/// The tray icon. Dropping it removes the icon.
pub struct Tray {
    hwnd: usize,
    model: Shared,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Tray {
    /// Shows the icon. `on` runs on the tray thread and must only queue.
    pub fn start(icon: Icon, model: Model, on: impl Fn(Cmd) + Send + 'static) -> Result<Tray, String> {
        // SAFETY: `data` is filled by `start_with` and lives through the call.
        let notify: Notify = Arc::new(|message, data| unsafe { Shell_NotifyIconW(message, data) }.as_bool());
        Self::start_with(notify, mimi_core::lang::code, icon, model, on)
    }

    pub fn start_with(notify: Notify, lang: fn() -> &'static str, icon: Icon, model: Model, on: impl Fn(Cmd) + Send + 'static) -> Result<Tray, String> {
        let model: Shared = Arc::new(Mutex::new(model));
        let shared = model.clone();
        let (ready, started) = mpsc::channel::<Result<usize, String>>();
        let thread = std::thread::Builder::new().name("mimi-tray".into()).spawn(move || run(notify, lang, icon, shared, Box::new(on), ready)).map_err(|e| e.to_string())?;
        let hwnd = started.recv().map_err(|_| "The tray thread stopped.".to_string())??;
        Ok(Tray { hwnd, model, thread: Some(thread) })
    }

    /// The state the menu shows the next time it opens.
    pub fn set(&self, model: Model) {
        *lock(&self.model) = model;
    }

    pub fn model(&self) -> Model {
        lock(&self.model).clone()
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: posts to our own window. WM_CANCELMODE ends a menu that is open, or its loop would outlive the close.
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_CANCELMODE, WPARAM(0), LPARAM(0));
            let _ = PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn make_icon(icon: &Icon) -> Result<HICON, String> {
    let (w, h) = (icon.width, icon.height);
    if !(1..=256).contains(&w) || !(1..=256).contains(&h) || icon.rgba.len() != (w * h * 4) as usize {
        return Err("The tray icon picture has the wrong size.".into());
    }
    let bgra: Vec<u8> = icon.rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    let and_mask = vec![0u8; (w.div_ceil(16) * 2 * h) as usize]; // 1 bit per pixel, rows of whole words; alpha decides
    // SAFETY: both buffers have the size CreateIcon reads for these dimensions.
    unsafe { CreateIcon(None, w as i32, h as i32, 1, 32, and_mask.as_ptr(), bgra.as_ptr()) }.map_err(|e| format!("tray icon: {e}"))
}

/// The menu for these items; the command id is the position plus 1. The caller destroys it.
fn build_menu(list: &[Item]) -> w62::core::Result<HMENU> {
    // SAFETY: each label is a NUL-ended string that lives through the call (Windows copies it).
    unsafe {
        let menu = CreatePopupMenu()?;
        for (i, item) in list.iter().enumerate() {
            let mut flags = MF_STRING;
            if !item.enabled {
                flags |= MF_GRAYED;
            }
            if item.checked {
                flags |= MF_CHECKED;
            }
            let label = crate::wide(item.label.replace('&', "&&"));
            AppendMenuW(menu, flags, i + 1, PCWSTR(label.as_ptr()))?;
        }
        Ok(menu)
    }
}

/// The command for the id TrackPopupMenu returned (0 = nothing chosen).
fn chosen(list: &[Item], id: i32) -> Option<Cmd> {
    list.get(usize::try_from(id).ok()?.checked_sub(1)?).filter(|i| i.enabled).map(|i| i.cmd)
}

fn add(hwnd: HWND, state: &State) {
    // SAFETY: a timer of our own window.
    unsafe {
        if (state.notify)(NIM_ADD, &state.data) {
            let _ = KillTimer(Some(hwnd), RETRY);
        } else {
            SetTimer(Some(hwnd), RETRY, RETRY_MS, None);
        }
    }
}

fn open_menu(hwnd: HWND) {
    let Some(state) = state() else { return };
    let list = items(&lock(&state.model), (state.lang)());
    let Ok(menu) = build_menu(&list) else { return };
    let mut pt = POINT::default();
    // SAFETY: our own window and menu. SetForegroundWindow and the WM_NULL make the menu close on a click elsewhere.
    let id = unsafe {
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, pt.x, pt.y, None, hwnd, None).0;
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        id
    };
    if let Some(cmd) = chosen(&list, id) {
        (state.on)(cmd);
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_TRAY && matches!(lp.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) {
        open_menu(hwnd);
        return LRESULT(0);
    }
    if let Some(s) = state()
        && msg == s.taskbar_created
    {
        add(hwnd, &s); // Explorer restarted: the icon is gone, add it again
        return LRESULT(0);
    }
    if msg == WM_TIMER && wp.0 == RETRY {
        if let Some(s) = state() {
            add(hwnd, &s);
        }
        return LRESULT(0);
    }
    match msg {
        // SAFETY: our own window.
        WM_CLOSE => unsafe {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        },
        WM_DESTROY => {
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: the default for every other message.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn window() -> Result<(HWND, HINSTANCE), String> {
    let err = |e: w62::core::Error| format!("tray window: {e}");
    // SAFETY: the class is registered before the window is made; a second registration fails harmlessly.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None).map_err(err)?.into();
        let class = w!("MimiShellTray");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class, ..Default::default() });
        // A normal hidden window, not a message-only one: only top-level windows hear "TaskbarCreated".
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class, w!("Mimi tray"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None).map_err(err)?;
        Ok((hwnd, instance))
    }
}

fn run(notify: Notify, lang: fn() -> &'static str, icon: Icon, model: Shared, on: Box<dyn Fn(Cmd)>, ready: mpsc::Sender<Result<usize, String>>) {
    let (hicon, hwnd) = match make_icon(&icon).and_then(|i| window().map(|w| (i, w.0))) {
        Ok(v) => v,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let mut data =
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, hIcon: hicon, ..Default::default() };
    for (to, from) in data.szTip.iter_mut().zip(TIP.encode_utf16()) {
        *to = from;
    }
    // SAFETY: a constant string.
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let state = std::rc::Rc::new(State { notify, data, taskbar_created, model, lang, on });
    STATE.with(|s| *s.borrow_mut() = Some(state.clone()));
    // An elevated Mimi must still hear the normal Explorer say "TaskbarCreated" (tray-icon allows it too).
    // SAFETY: our own window.
    let _ = unsafe { ChangeWindowMessageFilterEx(hwnd, taskbar_created, MSGFLT_ALLOW, None) };
    add(hwnd, &state);
    let _ = ready.send(Ok(hwnd.0 as usize));
    let mut msg = MSG::default();
    // SAFETY: the usual message loop.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
        // SAFETY: `msg` came from GetMessageW.
        unsafe { DispatchMessageW(&msg) };
    }
    (state.notify)(NIM_DELETE, &state.data);
    STATE.with(|s| *s.borrow_mut() = None);
    // SAFETY: the icon made above; the shell has its own copy.
    let _ = unsafe { DestroyIcon(hicon) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use w62::Win32::UI::WindowsAndMessaging::{GetMenuItemCount, GetMenuState, GetMenuStringW, MF_BYPOSITION, SendMessageW};

    fn icon() -> Icon {
        Icon { width: 16, height: 16, rgba: vec![255; 16 * 16 * 4] }
    }

    #[test]
    fn the_icon_is_added_again_after_explorer_restarts_and_removed_on_drop() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let l = log.clone();
        let notify: Notify = Arc::new(move |m, d| {
            let tip = String::from_utf16_lossy(&d.szTip).trim_end_matches('\0').to_string();
            l.lock().unwrap().push((m, tip));
            true
        });
        let tray = Tray::start_with(notify, || "en", icon(), Model::default(), |_| {}).unwrap();
        // SAFETY: our own test window; the message Explorer broadcasts.
        unsafe { SendMessageW(HWND(tray.hwnd as *mut _), RegisterWindowMessageW(w!("TaskbarCreated")), None, None) };
        drop(tray);
        let log = log.lock().unwrap();
        assert_eq!(*log, [(NIM_ADD, TIP.to_string()), (NIM_ADD, TIP.to_string()), (NIM_DELETE, TIP.to_string())]);
    }

    #[test]
    fn a_failed_add_is_tried_again() {
        let (tx, rx) = mpsc::channel();
        let tries = Arc::new(Mutex::new(0));
        let notify: Notify = Arc::new(move |m, _| {
            if m != NIM_ADD {
                return true;
            }
            let mut n = tries.lock().unwrap();
            *n += 1;
            let _ = tx.send(*n);
            *n > 1
        });
        let tray = Tray::start_with(notify, || "en", icon(), Model::default(), |_| {}).unwrap();
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(1)).unwrap(), 1);
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap(), 2);
        drop(tray);
    }

    #[test]
    fn a_wrong_icon_is_an_error() {
        let notify: Notify = Arc::new(|_, _| true);
        assert!(Tray::start_with(notify, || "en", Icon { width: 16, height: 16, rgba: vec![0; 3] }, Model::default(), |_| {}).is_err());
    }

    #[test]
    fn the_native_menu_holds_the_items_and_their_state() {
        let list = items(&Model { autostart: true, ..Default::default() }, "en");
        let menu = build_menu(&list).unwrap();
        // SAFETY: the menu made above, never shown.
        unsafe {
            assert_eq!(GetMenuItemCount(Some(menu)), 7);
            let mut buf = [0u16; 64];
            let n = GetMenuStringW(menu, 2, Some(&mut buf), MF_BYPOSITION);
            assert_eq!(String::from_utf16_lossy(&buf[..n as usize]), "Start with Windows");
            assert!(GetMenuState(menu, 2, MF_BYPOSITION) & MF_CHECKED.0 != 0);
            assert!(GetMenuState(menu, 0, MF_BYPOSITION) & MF_GRAYED.0 != 0);
            DestroyMenu(menu).unwrap();
        }
        assert_eq!(chosen(&list, 0), None);
        assert_eq!(chosen(&list, 1), None, "a greyed entry does nothing");
        assert_eq!(chosen(&list, 2), Some(Cmd::Settings));
        assert_eq!(chosen(&list, 7), Some(Cmd::Quit));
        assert_eq!(chosen(&list, 8), None);
    }
}
