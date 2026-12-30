//! Saves the installer and starts it as the Tauri updater does (passive NSIS, update mode, restart).

use super::{Error, Launch, Release, Rules, release};
use std::ffi::{OsStr, OsString};
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use w62::Win32::UI::Shell::ShellExecuteW;
use w62::Win32::UI::WindowsAndMessaging::SW_SHOW;
use w62::core::{PCWSTR, w};

/// Others may read (and so run) the file, but not write, rename or delete it.
const FILE_SHARE_READ: u32 = 1;

fn io(e: std::io::Error) -> Error {
    Error::Installer(e.to_string())
}

/// Writes the checked bytes to a new folder with a random name under `temp`.
pub(super) fn save(temp: &Path, version: &str, bytes: &[u8]) -> Result<PathBuf, Error> {
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).map_err(|e| Error::Installer(e.to_string()))?;
    let dir = temp.join(format!("Mimi-{version}-updater-{:016x}", u64::from_le_bytes(random)));
    std::fs::create_dir(&dir).map_err(io)?; // fails when it exists: nobody else's folder is used
    let path = dir.join(format!("Mimi-{version}-installer.exe"));
    OpenOptions::new().write(true).create_new(true).open(&path).and_then(|mut f| f.write_all(bytes)).map_err(io)?;
    Ok(path)
}

/// Holds the saved file so that it cannot change, checks what is really in it, and starts it while still holding it.
pub(super) fn run_checked(rules: &Rules, release: &Release, path: &Path, params: &OsStr, launch: &Launch) -> Result<(), Error> {
    let mut held = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path).map_err(io)?;
    let mut bytes = Vec::new();
    Read::by_ref(&mut held).take(rules.max_installer as u64 + 1).read_to_end(&mut bytes).map_err(io)?;
    release::verify(&bytes, &release.signature, &rules.pubkey, &release.version)?;
    let result = launch(path, params).map_err(Error::Installer);
    drop(held);
    result
}

/// Removes a saved installer that will not run, and its folder (only when it is empty then).
pub(super) fn discard(path: &Path) {
    let _ = std::fs::remove_file(path);
    if let Some(dir) = path.parent() {
        let _ = std::fs::remove_dir(dir);
    }
}

/// The plugin's NSIS arguments for installMode "passive": `/P /UPDATE /R /ARGS <the running app's arguments>`.
/// /P passive, /UPDATE keep shortcuts, Run value and data, /R start Mimi again.
pub fn installer_params(args: &[OsString]) -> OsString {
    let mut out: Vec<OsString> = ["/P", "/UPDATE", "/R", "/ARGS"].map(OsString::from).to_vec();
    out.extend(args.iter().map(|a| escape(a)));
    out.join(OsStr::new(" "))
}

/// From tauri-plugin-updater (MIT/Apache-2.0), itself from Rust's std: also quotes "/", so that NSIS does not read
/// an argument as one of its own switches.
fn escape(arg: &OsStr) -> OsString {
    let quote = arg.as_encoded_bytes().iter().any(|c| matches!(c, b' ' | b'\t' | b'/')) || arg.is_empty();
    let mut cmd: Vec<u16> = Vec::new();
    if quote {
        cmd.push(u16::from(b'"'));
    }
    let mut backslashes = 0;
    for x in arg.encode_wide() {
        if x == u16::from(b'\\') {
            backslashes += 1;
        } else {
            if x == u16::from(b'"') {
                cmd.extend((0..=backslashes).map(|_| u16::from(b'\\'))); // n+1 more before an inner quote
            }
            backslashes = 0;
        }
        cmd.push(x);
    }
    if quote {
        cmd.extend((0..backslashes).map(|_| u16::from(b'\\'))); // n more before the closing quote
        cmd.push(u16::from(b'"'));
    }
    OsString::from_wide(&cmd)
}

/// The real launcher.
pub(super) fn launch(path: &Path, params: &OsStr) -> Result<(), String> {
    let (file, params) = (crate::wide(path), crate::wide(params));
    // SAFETY: NUL-ended strings that live through the call.
    let r = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(file.as_ptr()), PCWSTR(params.as_ptr()), None, SW_SHOW) };
    if r.0 as isize > 32 { Ok(()) } else { Err(format!("Windows could not start the installer (code {}).", r.0 as isize)) }
}
