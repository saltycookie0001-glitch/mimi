//! The Windows parts that Tauri and its plugins gave to Mimi (mimi-native). No drawing.
//! Callbacks only queue: they run on a thread of this crate (or inside a Windows call) and must return at once.
//! Duties of the host are written on each function.

pub mod autostart;
pub mod dialog;
pub mod dragout;
pub mod drop;
pub mod fullscreen;
pub mod hotkey;
pub mod opener;
pub mod pick;
pub mod prefs;
pub mod quicknote;
pub mod single;
pub mod tray;
pub mod update;
pub mod volume;
pub mod winwatch;

/// A NUL-ended UTF-16 copy of a string, for Win32 calls.
pub(crate) fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.as_ref().encode_wide().chain(Some(0)).collect()
}
