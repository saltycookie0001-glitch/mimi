//! The opener the core calls (`mimi_core::host::Opener`): a web address in the default browser, a file with its
//! program, or a file shown in Explorer. The core checks its allow-lists (meeting hosts, calendar pages, fixed
//! addresses) before the call. This is the last gate: https only, and only the file kinds Mimi makes or keeps,
//! so no path can ever start a program. Never log the address: a login address carries a one-time state.

use mimi_core::host::{Open, Opener};
use std::path::Path;
use std::sync::Arc;
use url::Url;
use w62::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use w62::Win32::UI::Shell::{SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteW};
use w62::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use w62::core::{PCWSTR, w};

/// The converter's targets (convert.ts GROUPS) and the shelf's files.
const OPENABLE: [&str; 33] = [
    "avif", "bmp", "csv", "docx", "epub", "flac", "gif", "html", "ico", "jpeg", "jpg", "m4a", "md", "mkv", "mov", "mp3", "mp4", "odp", "ods", "odt", "ogg", "opus", "pdf", "png", "pptx", "rtf", "tif",
    "tiff", "txt", "wav", "webm", "webp", "xlsx",
];

/// The request to run, or why not. A web address comes back in its parsed form: what was checked is what opens.
fn check(what: Open) -> Result<Open, String> {
    match &what {
        Open::Url(u) => {
            let u = Url::parse(u).map_err(|_| "Not a web address.".to_string())?;
            if u.scheme() != "https" || u.host_str().is_none() {
                return Err("Only https addresses open.".into());
            }
            return Ok(Open::Url(u.into()));
        }
        Open::Path(p) => {
            let ext = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if !OPENABLE.contains(&ext.as_str()) {
                return Err("Mimi does not open this kind of file.".into());
            }
            existing(p)?;
        }
        Open::Reveal(p) => existing(p)?,
    }
    Ok(what)
}

fn existing(p: &Path) -> Result<(), String> {
    (p.is_absolute() && p.is_file()).then_some(()).ok_or_else(|| "That file is gone.".into())
}

/// An opener that checks every request and then hands it to `run` (tests record it).
pub fn opener_with(run: impl Fn(&Open) -> Result<(), String> + Send + Sync + 'static) -> Opener {
    Arc::new(move |what| run(&check(what)?))
}

/// The real one.
pub fn opener() -> Opener {
    opener_with(|what| {
        let what = what.clone();
        // The shell wants COM on the calling thread: use a short one of our own.
        std::thread::spawn(move || shell(&what)).join().unwrap_or_else(|_| Err("Could not open it.".into()))
    })
}

fn shell(what: &Open) -> Result<(), String> {
    // SAFETY: NUL-ended strings that live through each call; COM is closed on this thread again.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = match what {
            Open::Url(u) => execute(&crate::wide(u)),
            Open::Path(p) => execute(&crate::wide(p)),
            Open::Reveal(p) => {
                let name = crate::wide(p);
                let mut item = std::ptr::null_mut();
                SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut item, 0, None).map_err(|e| e.to_string()).and_then(|()| {
                    let r = SHOpenFolderAndSelectItems(item, None, 0).map_err(|e| e.to_string());
                    CoTaskMemFree(Some(item.cast()));
                    r
                })
            }
        };
        if com.is_ok() {
            CoUninitialize();
        }
        result
    }
}

/// SAFETY: `file` is NUL-ended.
unsafe fn execute(file: &[u16]) -> Result<(), String> {
    // SAFETY: see above.
    let r = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(file.as_ptr()), None, None, SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(()) } else { Err("Windows could not open it.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn only_https_and_known_file_kinds_pass() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = seen.clone();
        let open = opener_with(move |o| {
            s.lock().unwrap().push(o.clone());
            Ok(())
        });
        let dir = std::env::temp_dir().join(format!("mimi-shell-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (pdf, exe) = (dir.join("a.PDF"), dir.join("a.exe"));
        std::fs::write(&pdf, "x").unwrap();
        std::fs::write(&exe, "x").unwrap();
        for ok in [Open::Url("https://meet.google.com/abc".into()), Open::Path(pdf.clone()), Open::Reveal(pdf.clone()), Open::Reveal(exe.clone())] {
            assert!(open(ok.clone()).is_ok(), "{ok:?}");
        }
        for bad in ["http://example.com", "file:///C:/Windows/System32/calc.exe", "ms-settings:privacy", "C:\\x.exe", "javascript:alert(1)", ""] {
            assert!(open(Open::Url(bad.into())).is_err(), "{bad}");
        }
        for bad in [exe, dir.join("gone.pdf"), "a.pdf".into(), dir.join("x.pdf.lnk"), dir.clone()] {
            assert!(open(Open::Path(bad.clone())).is_err(), "{bad:?}");
        }
        assert_eq!(seen.lock().unwrap().len(), 4);
        open(Open::Url("HTTPS://Meet.Google.com/a b".into())).unwrap();
        assert_eq!(seen.lock().unwrap().last(), Some(&Open::Url("https://meet.google.com/a%20b".into())), "the parsed form opens");
        let _ = std::fs::remove_dir_all(dir);
    }
}
