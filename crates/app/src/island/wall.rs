//! Where Mimi's colour comes from: the cover of the song (island/strip.rs gives it) and the desktop wallpaper. The
//! wallpaper is only read, small, on its own thread, and again only when its path or file time differs. Its path is
//! never logged.

use super::Island;
use crate::pet::tone::{self, Fade};
use std::cell::Cell;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
use windows::core::{PCWSTR, PWSTR};

/// The largest file, side and decoder memory for a wallpaper.
const MAX_BYTES: usize = 32_000_000;
const MAX_SIDE: u32 = 12_000;
const MAX_ALLOC: u64 = 256 << 20;

type Key = Option<(PathBuf, Option<SystemTime>)>;

#[derive(Default)]
pub(super) struct Tones {
    /// The leading colour of the song's cover; it counts while a song plays or is paused.
    pub song: Option<u32>,
    pub live: bool,
    wallpaper: Option<u32>,
    /// The picture that `wallpaper` is of.
    key: Key,
    /// The number of the last look; an older answer is dropped.
    look: u32,
    pub fade: Fade,
}

impl Tones {
    pub fn wanted(&self) -> Option<u32> {
        tone::source(self.song.filter(|_| self.live), self.wallpaper)
    }
}

thread_local! {
    static ANSWER: Cell<Option<(u32, Key, Option<u32>)>> = const { Cell::new(None) };
}

/// A test run never reads the owner's wallpaper.
fn testing() -> bool {
    crate::win::TEST_MESSAGES.load(std::sync::atomic::Ordering::Relaxed) || crate::panels::shelf::testing()
}

fn path() -> Option<PathBuf> {
    if testing() {
        return std::env::var_os("MIMI_TEST_WALLPAPER").map(PathBuf::from);
    }
    of_main_screen().or_else(of_desktop)
}

fn wide(text: &[u16]) -> Option<PathBuf> {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    (end > 0).then(|| std::ffi::OsString::from_wide(&text[..end]).into())
}

/// A string that COM gave, freed after the copy.
fn taken(text: PWSTR) -> Vec<u16> {
    // SAFETY: a NUL-terminated string of the task allocator, freed once.
    unsafe {
        let mut out = text.as_wide().to_vec();
        out.push(0);
        CoTaskMemFree(Some(text.0.cast_const().cast()));
        out
    }
}

/// The picture of the screen at (0, 0).
fn of_main_screen() -> Option<PathBuf> {
    // SAFETY: COM for this thread, closed after the objects are gone.
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return None;
        }
        let found = (|| {
            let desktop: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).ok()?;
            (0..desktop.GetMonitorDevicePathCount().ok()?).find_map(|i| {
                let id = taken(desktop.GetMonitorDevicePathAt(i).ok()?);
                let r = desktop.GetMonitorRECT(PCWSTR(id.as_ptr())).ok()?;
                if r.left != 0 || r.top != 0 || r.right <= 0 || r.bottom <= 0 {
                    return None;
                }
                wide(&taken(desktop.GetWallpaper(PCWSTR(id.as_ptr())).ok()?))
            })
        })();
        CoUninitialize();
        found
    }
}

fn of_desktop() -> Option<PathBuf> {
    let mut text = [0u16; 1024];
    // SAFETY: the buffer is as long as the size says.
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, text.len() as u32, Some(text.as_mut_ptr().cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.ok()?;
    wide(&text)
}

/// The leading colour of a picture file. None: missing, too large, damaged or without a colour.
fn colour_of(file: &Path) -> Option<u32> {
    let meta = std::fs::metadata(file).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
        return None;
    }
    let pixels = mimi_core::media::cover::square_within(&std::fs::read(file).ok()?, 64, 0, (MAX_BYTES, MAX_SIDE, MAX_ALLOC))?;
    tone::leading(&pixels)
}

impl Island {
    /// Looks at the wallpaper on a thread of its own; the answer comes back as "wallpaper".
    pub(super) fn wall_check(&mut self) {
        self.tones.look = self.tones.look.wrapping_add(1);
        let (look, last) = (self.tones.look, self.tones.key.clone());
        std::thread::spawn(move || {
            // SAFETY: this thread itself.
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
            let key = path().map(|p| {
                let time = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
                (p, time)
            });
            if key == last {
                return;
            }
            let colour = key.as_ref().and_then(|k| colour_of(&k.0));
            let _ = slint::invoke_from_event_loop(move || {
                ANSWER.set(Some((look, key, colour)));
                crate::events::push(crate::events::Ev::Core("wallpaper".into(), serde_json::Value::Null));
            });
        });
    }

    pub(super) fn wall_answer(&mut self) {
        if let Some((_, key, colour)) = ANSWER.take().filter(|a| a.0 == self.tones.look) {
            (self.tones.key, self.tones.wallpaper) = (key, colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_damaged_picture_has_no_colour() {
        assert_eq!(colour_of(Path::new("no such picture.jpg")), None);
        assert_eq!(colour_of(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")), None);
    }
}
