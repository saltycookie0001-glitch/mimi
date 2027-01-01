//! The Windows parts from mimi-shell: the tray icon, the hotkeys, the full-screen watch and the window glance. Each
//! runs on a thread of that crate and only queues a [`Sig`] here; island/host.rs acts on it.
//!
//! A test run (`fake`) gets the same threads with fake calls: no icon and no hotkey appear on the owner's desktop.

use crate::events::{self, Ev};
use crate::log::note;
use mimi_shell::fullscreen::{self, Cover, Watch};
use mimi_shell::hotkey::{self, Hotkeys, Key, Keys};
use mimi_shell::pick;
use mimi_shell::tray::{Cmd, Icon, Model, Notify, Tray};
use mimi_shell::winwatch;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_NAME};
use windows::Win32::System::Threading::GetCurrentThreadId;

#[derive(Debug, PartialEq)]
pub enum Sig {
    Tray(Cmd),
    Key(Key),
    Cover(Cover),
    /// The tray's login asks for its setup page.
    Setup(&'static str),
    /// The centre of a window that just opened, physical screen px.
    Glance(f64, f64),
    /// The glance is over: the eyes go back to the cursor.
    GlanceEnd,
    /// Take the keyboard for the panel that a hotkey opened.
    Grab,
    /// Put the cursor into its field.
    Focus,
    /// The quick note was saved, or the empty field was sent.
    NoteDone(bool),
    /// Close the shelf that Ctrl+Alt+N opened.
    CloseNote,
    /// A setting that the tray menu shows has changed.
    Refresh,
    /// Test: a full-screen app is (not) there; the real watch is off from the first one.
    TestCover(bool),
    /// Test: a key or a click of a made-up pick (picker::test).
    TestPick(u8),
    /// Test: the system volume is now at this percent (the real one is not touched).
    TestVolume(u8),
    /// The Home key of the colour picker.
    PickHome,
    /// The cursor left the tucked line a moment ago.
    Unhover,
    /// The pick is over, with its colour.
    Picked(Option<String>),
    /// The colour is on the clipboard (or it was refused).
    Copied(String, bool),
}

struct Parts {
    tray: Option<Tray>,
    keys: Option<Arc<Hotkeys>>,
    watch: Option<Watch>,
}

thread_local!(static PARTS: RefCell<Option<Parts>> = const { RefCell::new(None) });

/// What the fake calls saw, for the log at exit.
static ADDS: AtomicU32 = AtomicU32::new(0);
static PAUSED: AtomicBool = AtomicBool::new(false);
static DELETES: AtomicU32 = AtomicU32::new(0);
static KEY_LOG: OnceLock<Arc<Mutex<Vec<String>>>> = OnceLock::new();

/// Queues one signal from any thread.
pub fn post(sig: Sig) {
    // Fails only when the loop has ended.
    let _ = slint::invoke_from_event_loop(move || events::push(Ev::Host(sig)));
}

/// True for a test run: a test switch or variable, or a desktop that is not the one the user sees.
pub fn fake() -> bool {
    static FAKE: OnceLock<bool> = OnceLock::new();
    *FAKE.get_or_init(|| {
        const SWITCHES: [&str; 11] = ["--theme", "--reduced-motion", "--no-sleep", "--no-input", "--off-screen", "--log-input", "--dump-png", "--open", "--cycle", "--quit-after", "--follow-loop"];
        crate::panels::shelf::testing() || std::env::args().any(|a| SWITCHES.contains(&a.as_str())) || std::env::var_os("MIMI_TEST_MUTE").is_some() || desktop() != "Default"
    })
}

pub fn desktop() -> String {
    let mut name = [0u16; 64];
    // SAFETY: the desktop handle of this thread is not closed by us; the buffer size is given in bytes.
    unsafe {
        let Ok(desktop) = GetThreadDesktop(GetCurrentThreadId()) else { return String::new() };
        if GetUserObjectInformationW(HANDLE(desktop.0), UOI_NAME, Some(name.as_mut_ptr().cast()), size_of_val(&name) as u32, None).is_err() {
            return String::new();
        }
    }
    String::from_utf16_lossy(&name).trim_end_matches('\0').to_owned()
}

/// The tray picture of mimi-1.2 (its 32 px icon).
fn icon() -> Result<Icon, String> {
    let mut picture = image::load_from_memory(include_bytes!("../assets/tray.png")).map_err(|e| e.to_string())?.to_rgba8();
    // The trial's mark, so that its icon is not taken for that of the installed Mimi: an orange corner.
    let (w, h) = picture.dimensions();
    for y in h * 9 / 16..h {
        for x in w * 9 / 16..w {
            picture.put_pixel(x, y, image::Rgba([255, 120, 0, 255]));
        }
    }
    Ok(Icon { width: w, height: h, rgba: picture.into_raw() })
}

fn tray(model: Model) -> Result<Tray, String> {
    let on = |cmd| post(Sig::Tray(cmd));
    if !fake() {
        return Tray::start(icon()?, model, on);
    }
    // 0 is NIM_ADD, 2 is NIM_DELETE.
    let notify: Notify = Arc::new(|message, _| {
        match message.0 {
            0 => ADDS.fetch_add(1, Relaxed),
            2 => DELETES.fetch_add(1, Relaxed),
            _ => 0,
        };
        true
    });
    Tray::start_with(notify, mimi_core::lang::code, icon()?, model, on)
}

fn hotkeys() -> Option<Arc<Hotkeys>> {
    let on = |key| match key {
        // Straight to the pick thread.
        Key::PickEnter => pick::pressed(true),
        Key::PickEsc => pick::pressed(false),
        _ => post(Sig::Key(key)),
    };
    let keys = if fake() {
        // MIMI_TEST_KEY_TAKEN=M, N, C, T or E (Esc): as if another program held that key.
        let taken = std::env::var("MIMI_TEST_KEY_TAKEN").unwrap_or_default();
        let taken = [("M", Key::Tuck), ("N", Key::Note), ("C", Key::Color), ("T", Key::Today), ("E", Key::PickEsc)].into_iter().filter(|(c, _)| taken.contains(c)).map(|(_, k)| k).collect();
        let api = hotkey::Fake { taken, ..Default::default() };
        let _ = KEY_LOG.set(api.log.clone());
        Hotkeys::start_with(api, on)
    } else {
        Hotkeys::start(on)
    }?;
    // Each on its own: a key that the installed Mimi holds is logged once and left to it.
    for key in hotkey::MAIN {
        if !keys.register(key) {
            crate::log::keep!("hotkey {key:?} is not available: another program holds it");
        }
    }
    Some(Arc::new(keys))
}

/// For the picker, on the UI thread: Enter and Esc are taken through the hotkey thread while a pick runs.
pub fn keys() -> Option<Arc<dyn hotkey::Keys>> {
    PARTS.with_borrow(|p| p.as_ref().and_then(|p| p.keys.clone()).map(|k| k as Arc<dyn hotkey::Keys>))
}

/// On the UI thread, after the pet's window exists. `window` is that window.
pub fn start(window: usize, glance: bool, model: Model) {
    note!("host parts fake={}", fake());
    let tray = tray(model).inspect_err(|_| crate::log::keep!("no tray icon")).ok();
    let keys = hotkeys();
    let watch = fullscreen::watch(window as isize, |cover| {
        // A look that was under way when a test took over must not undo its cover.
        if !PAUSED.load(Relaxed) {
            post(Sig::Cover(cover));
        }
    });
    winwatch::on_glance(|x, y| post(Sig::Glance(x, y)));
    winwatch::enable(glance);
    PARTS.set(Some(Parts { tray, keys, watch: Some(watch) }));
}

/// What the tray menu shows the next time it opens.
pub fn set_model(model: Model) {
    PARTS.with_borrow(|p| {
        if let Some(tray) = p.as_ref().and_then(|p| p.tray.as_ref()) {
            tray.set(model);
        }
    });
}

/// Test only: the real full-screen watch must not undo a test cover.
pub fn pause_watch() {
    PAUSED.store(true, Relaxed);
    PARTS.with_borrow_mut(|p| p.as_mut().map(|p| p.watch = None));
}

/// The hooks, the hotkeys and the icon go. Safe to call twice.
pub fn stop(limit: Duration) {
    let Some(Parts { tray, keys, watch }) = PARTS.with(|p| p.try_borrow_mut().ok().and_then(|mut p| p.take())) else { return };
    drop(watch);
    // A running pick gives its hook and its keys back first.
    let picked = pick::stop_and_wait(limit / 4);
    // Its "done" may never run now: the magnifier goes here, not with the thread's locals after main.
    crate::picker::shut();
    let glance = winwatch::stop_and_wait(limit / 2);
    let gone = mimi_core::within(limit, move || {
        drop(keys);
        drop(tray);
        true
    });
    note!("host parts removed hooks={glance} tray_keys={gone} pick={picked}");
    if fake() {
        let keys = KEY_LOG.get().map(|l| l.lock().unwrap_or_else(|e| e.into_inner()).join(", ")).unwrap_or_default();
        note!("test: tray adds={} deletes={} keys: {keys}", ADDS.load(Relaxed), DELETES.load(Relaxed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tray_picture_is_readable() {
        let i = icon().unwrap();
        assert_eq!((i.width, i.height, i.rgba.len()), (32, 32, 4096));
    }
}
