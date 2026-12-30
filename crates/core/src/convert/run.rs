//! Runs the engine for one conversion (the Rust port of convert.py's run(), call() and run_lo()).
//! Paths go to the engine as separate arguments, never through a shell. Everything an engine
//! writes while it works (LibreOffice profile, Pandoc's middle file, error text) lives in one
//! temp folder that is removed at the end. Call this from a worker thread: it blocks.

use super::pics;
use super::route::{Engine, build_cmd, choose, ext, lo_cmd};
use crate::convert_setup::{find, has_latex, hidden, label};
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// The error of a conversion that the user stopped.
pub const CANCELLED: &str = "Cancelled.";

/// A private temp folder, removed when dropped; and the job's stop flag.
struct Tmp(PathBuf, Arc<AtomicBool>);

/// Best effort, once per run of Mimi: remove temp folders that a killed Mimi left over (older than a day).
fn sweep() {
    let Some(old) = std::time::SystemTime::now().checked_sub(Duration::from_secs(24 * 3600)) else { return };
    for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with("mimi-conv-") && e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < old) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

impl Tmp {
    fn new() -> Result<Self, String> {
        static SWEPT: std::sync::Once = std::sync::Once::new();
        SWEPT.call_once(sweep);
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        // The clock alone gives two jobs that start together the same name: count them too.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("mimi-conv-{}-{n}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir(&dir).map_err(|e| e.to_string())?; // never a folder that already exists
        Ok(Tmp(dir, Arc::default()))
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The last real line of an engine's error text, cut to fit the panel.
fn last_line(text: &str, fallback: &str) -> String {
    text.lines().rfind(|l| !l.trim().is_empty()).unwrap_or(fallback).trim().chars().take(160).collect()
}

/// Runs an engine. A timeout kills the whole process tree (soffice.exe starts soffice.bin: it
/// would keep the profile locked). Err is the engine's last error line.
fn call(args: Vec<OsString>, path: &str, tmp: &Tmp, secs: u64, fallback: &str) -> Result<(), String> {
    if tmp.1.load(Ordering::SeqCst) {
        return Err(CANCELLED.into());
    }
    let log = tmp.0.join("engine-error.log");
    let mut cmd = Command::new(&args[0]);
    // Last guard: a NUL in an environment value makes spawn fail with "nul byte found".
    cmd.args(&args[1..]).env("PATH", path.replace('\0', "")).stdin(Stdio::null()).stdout(Stdio::null());
    cmd.stderr(std::fs::File::create(&log).map_err(|e| e.to_string())?);
    let name = Path::new(&args[0]).file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let mut child = hidden(&mut cmd).spawn().map_err(|e| format!("Cannot start {name}: {e}"))?;
    let end = Instant::now() + Duration::from_secs(secs);
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if Instant::now() < end && !tmp.1.load(Ordering::SeqCst) => std::thread::sleep(Duration::from_millis(100)),
            _ => break None,
        }
    };
    let Some(status) = status else {
        let _ = hidden(Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()])).output();
        let _ = child.kill();
        let _ = child.wait();
        return Err(if tmp.1.load(Ordering::SeqCst) { CANCELLED.into() } else { format!("Engine timed out after {secs} s.") });
    };
    if status.success() {
        return Ok(());
    }
    Err(last_line(&String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()), fallback))
}

/// LibreOffice writes <input stem>.<ext> and overwrites what is there: so it writes into a new
/// temp folder, and only its own new file is moved to OUT. The user's files are never touched.
fn run_lo(exe: &Path, inp: &Path, out: &Path, path: &str, tmp: &Tmp) -> Result<(), String> {
    let (outdir, profile) = (tmp.0.join("out"), tmp.0.join("profile"));
    std::fs::create_dir_all(&outdir).map_err(|e| e.to_string())?;
    let uri = url::Url::from_file_path(&profile).map_err(|_| "Bad temp folder.".to_string())?;
    let target = ext(out);
    let none = "LibreOffice made no file (no export filter for this pair?).";
    call(lo_cmd(exe, inp, &outdir, &target, uri.as_str()), path, tmp, 240, none)?;
    let stem = inp.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let made = outdir.join(format!("{stem}.{target}"));
    if !made.metadata().is_ok_and(|m| m.is_file() && m.len() > 0) {
        return Err(none.into());
    }
    // rename fails across drives (the temp folder and OUT can be on different ones).
    std::fs::rename(&made, out).or_else(|_| std::fs::copy(&made, out).map(drop)).map_err(|e| e.to_string())
}

fn engine_path(tool: &str, path: &str) -> Result<PathBuf, String> {
    find(tool, path).ok_or_else(|| format!("{} is missing: open the converter and click Install.", label(tool)))
}

fn work(inp: &Path, out: &Path, path: &str, tmp: &Tmp) -> Result<(), String> {
    let engine = choose(&ext(inp), &ext(out), has_latex(path)).map_err(|why| format!("No route: {why}"))?;
    match engine {
        Engine::Libreoffice => run_lo(&engine_path("libreoffice", path)?, inp, out, path, tmp),
        Engine::PandocLo => {
            let (pandoc, lo) = (engine_path("pandoc", path)?, engine_path("libreoffice", path)?);
            let stem = out.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let mid = tmp.0.join(format!("{stem}.docx"));
            let cmd: Vec<OsString> = vec![pandoc.into(), "--sandbox".into(), inp.into(), "-o".into(), mid.clone().into()];
            call(cmd, path, tmp, 120, "Pandoc failed.")?;
            run_lo(&lo, &mid, out, path, tmp)
        }
        _ => {
            // Pictures: Rust does them; ImageMagick only for what the crate cannot read or write.
            if engine == Engine::Imagemagick && pics::native(&ext(inp), &ext(out)) {
                match pics::convert(inp, out) {
                    Ok(()) => return Ok(()),
                    Err(pics::Fail::Stop(why)) => return Err(why),
                    Err(pics::Fail::Retry(why)) if find("imagemagick", path).is_none() => return Err(why),
                    Err(pics::Fail::Retry(_)) => {}
                }
            }
            let exe = engine_path(engine.tools()[0], path)?;
            // ImageMagick and FFmpeg read [ ] % * ? in a name as a frame list or a pattern, and could take another
            // file. They get a plain copy of such a file.
            let plain = tmp.0.join(format!("input.{}", ext(inp)));
            let inp = if inp.to_string_lossy().contains(['[', ']', '%', '*', '?']) {
                std::fs::copy(inp, &plain).map_err(|e| format!("Cannot open the file: {e}"))?;
                plain.as_path()
            } else {
                inp
            };
            let cmd = build_cmd(engine, &exe, inp, out).ok_or("No command.")?;
            call(cmd, path, tmp, if engine == Engine::Ffmpeg { 600 } else { 120 }, "The conversion failed.")?;
            // Only a new, non-empty file counts as success.
            if out.metadata().is_ok_and(|m| m.is_file() && m.len() > 0) { Ok(()) } else { Err("The conversion made no file.".into()) }
        }
    }
}

/// Runs the engine into a file of the private temp folder. The source is only read.
fn produce(inp: &Path, target: &str, path: &str, cancel: &Arc<AtomicBool>) -> Result<(Tmp, PathBuf), String> {
    let mut tmp = Tmp::new()?;
    tmp.1 = cancel.clone();
    // A file that another program holds gets its own message, not an engine's.
    std::fs::File::open(inp).map_err(|e| format!("Cannot open the file: {e}"))?;
    let made = tmp.0.join(format!("result.{target}"));
    let done = work(inp, &made, path, &tmp);
    if cancel.load(Ordering::SeqCst) {
        return Err(CANCELLED.into());
    }
    done?;
    // Only a new, non-empty file counts as success.
    if !made.metadata().is_ok_and(|m| m.is_file() && m.len() > 0) {
        return Err("The conversion made no file.".into());
    }
    Ok((tmp, made))
}

/// Writes all of `from` into a new file with an own name in `dir`. On any failure (a full disk, a stop) that file is
/// removed again.
fn write_part(mut from: impl Read, dir: &Path, cancel: &AtomicBool) -> Result<PathBuf, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let part = dir.join(format!("mimi-part-{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let save = |e: std::io::Error| format!("Cannot save next to the original: {e}");
    let mut to = std::fs::OpenOptions::new().write(true).create_new(true).open(&part).map_err(save)?;
    let mut buf = vec![0u8; 1 << 20];
    let copied = loop {
        if cancel.load(Ordering::SeqCst) {
            break Err(CANCELLED.to_string());
        }
        match from.read(&mut buf) {
            Ok(0) => break to.sync_all().map_err(save),
            Ok(n) => {
                if let Err(e) = to.write_all(&buf[..n]) {
                    break Err(save(e));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => break Err(save(e)),
        }
    };
    drop(to);
    match copied {
        Ok(()) => Ok(part),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

/// `made` becomes a part file next to the input, then takes the name that `name` reserves (an empty file that only this
/// job owns). No other existing file is ever replaced.
fn publish(made: &Path, dir: &Path, cancel: &AtomicBool, name: impl FnOnce() -> Result<PathBuf, String>) -> Result<PathBuf, String> {
    let from = std::fs::File::open(made).map_err(|e| e.to_string())?;
    let part = write_part(from, dir, cancel)?;
    let done = name().and_then(|out| match std::fs::rename(&part, &out) {
        Ok(()) => Ok(out),
        Err(e) => {
            let _ = std::fs::remove_file(&out);
            Err(format!("Cannot save next to the original: {e}"))
        }
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

/// Converts `inp` to a new file next to it. The name is reserved only when the result is complete, so a stopped, failed
/// or killed job leaves no file under a result name. `path` is the PATH the engines run with.
pub(super) fn convert_new(inp: &Path, target: &str, path: &str, cancel: &Arc<AtomicBool>) -> Result<PathBuf, String> {
    let (_tmp, made) = produce(inp, target, path, cancel)?;
    publish(&made, inp.parent().unwrap_or(Path::new(".")), cancel, || super::reserve(inp, target))
}

/// Converts `inp` to `out`: a file the caller made (it reserves the name with create_new), which is removed again
/// when the conversion fails. `path` is the PATH the engines run with.
pub fn convert(inp: &Path, out: &Path, path: &str) -> Result<(), String> {
    let cancel = Arc::default();
    let r = produce(inp, &ext(out), path, &cancel).and_then(|(_tmp, made)| publish(&made, out.parent().unwrap_or(Path::new(".")), &cancel, || Ok(out.to_path_buf())));
    if r.is_err() {
        let _ = std::fs::remove_file(out); // no half-written file next to the user's original
    }
    r.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    /// A source that stops with "disk full" after the first bytes: the write into the destination fails the same way.
    struct Full(bool);
    impl Read for Full {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            if std::mem::replace(&mut self.0, true) {
                return Err(std::io::ErrorKind::StorageFull.into());
            }
            b[0] = 1;
            Ok(1)
        }
    }

    #[test]
    fn a_failed_write_leaves_nothing() {
        let tmp = Tmp::new().unwrap();
        let err = write_part(Full(false), &tmp.0, &AtomicBool::new(false)).unwrap_err();
        assert!(err.starts_with("Cannot save next to the original: "), "{err}");
        assert_eq!(write_part(&b"x"[..], &tmp.0, &AtomicBool::new(true)), Err(CANCELLED.to_string()));
        assert!(names(&tmp.0).is_empty(), "{:?}", names(&tmp.0));
        // No name to take (all taken, or the folder refuses): the part file goes too.
        std::fs::write(tmp.0.join("made"), "x").unwrap();
        let r = publish(&tmp.0.join("made"), &tmp.0, &AtomicBool::new(false), || Err("Too many files with that name.".into()));
        assert!(r.is_err());
        assert_eq!(names(&tmp.0), ["made"]);
    }

    #[test]
    fn cancel_ends_a_running_engine() {
        let tmp = Tmp::new().unwrap();
        let stop = tmp.1.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            stop.store(true, Ordering::SeqCst);
        });
        let began = Instant::now();
        let cmd = ["powershell.exe", "-NoProfile", "-Command", "Start-Sleep 60"].map(OsString::from).to_vec();
        let r = call(cmd, &std::env::var("PATH").unwrap(), &tmp, 90, "failed");
        t.join().unwrap();
        assert_eq!(r, Err(CANCELLED.to_string()));
        assert!(began.elapsed() < Duration::from_secs(15), "{:?}", began.elapsed());
    }

    /// A PATH with NUL bytes (a bad registry value) must not stop an engine from starting.
    #[test]
    fn dirty_path_still_starts_an_engine() {
        let tmp = Tmp::new().unwrap();
        let cmd = ["cmd.exe", "/c", "exit", "0"].map(OsString::from).to_vec();
        let r = call(cmd, "C:\\Windows\\System32;\0garbage\0", &tmp, 20, "failed");
        assert_eq!(r, Ok(()));
    }

    /// Real conversions with whatever engines this PC has. Run: cargo test --lib e2e -- --ignored --nocapture
    #[test]
    #[ignore]
    fn e2e() {
        let path = crate::convert_setup::fresh_path();
        let dir = std::env::temp_dir().join(format!("mimi-e2e-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ff = find("ffmpeg", &path);
        let mk = |args: &[&str]| {
            let ff = ff.as_ref().expect("ffmpeg makes the test inputs");
            assert!(Command::new(ff).args(["-y", "-loglevel", "error"]).args(args).status().unwrap().success());
        };
        std::fs::write(dir.join("a.md"), "# Hello\n\nSome *text*.\n").unwrap();
        std::fs::write(dir.join("a.csv"), "a,b\n1,2\n").unwrap();
        std::fs::write(dir.join("a.txt"), "Plain text.\nSecond line.\n").unwrap();
        assert!(!path.contains('\0'), "NUL in the PATH Mimi builds");
        let (png, mov) = (dir.join("a.png"), dir.join("a.mov"));
        if ff.is_some() {
            mk(&["-f", "lavfi", "-i", "testsrc=size=65x65:rate=5:duration=1", "-frames:v", "1", png.to_str().unwrap()]);
            mk(&["-f", "lavfi", "-i", "testsrc=size=65x65:rate=5:duration=1", mov.to_str().unwrap()]);
        }
        let cases = [
            ("pandoc", "a.md", "docx"),
            ("pandoc", "a.md", "html"),
            ("imagemagick", "a.png", "ico"),
            ("imagemagick", "a.png", "pdf"),
            ("ffmpeg", "a.mov", "mp4"),
            ("ffmpeg", "a.mov", "gif"),
            ("ffmpeg", "a.mov", "png"),
            ("libreoffice", "a.csv", "xlsx"),
            ("libreoffice", "a.md", "pdf"),
            ("libreoffice", "a.txt", "pdf"),
        ];
        for (tool, src, to) in cases {
            let inp = dir.join(src);
            if find(tool, &path).is_none() || !inp.exists() || (to == "pdf" && src != "a.png" && find("pandoc", &path).is_none()) {
                println!("SKIP {tool} {src} -> {to}");
                continue;
            }
            let out = dir.join(format!("out-{src}.{to}"));
            convert(&inp, &out, &path).unwrap_or_else(|e| panic!("{tool} {src} -> {to}: {e}"));
            println!("OK   {tool} {src} -> {to}: {} bytes", out.metadata().unwrap().len());
        }
        // Text targets (Pandoc, LibreOffice), with a PATH that has NUL bytes in it: they must still start.
        let dirty = format!("{path};\0junk\0");
        let text = [
            ("pandoc", "a.txt", "md"),
            ("pandoc", "a.md", "txt"),
            ("pandoc", "a.txt", "html"),
            ("pandoc", "out-a.md.docx", "md"),
            ("pandoc", "out-a.md.html", "txt"),
            ("libreoffice", "out-a.md.docx", "txt"),
            ("libreoffice", "out-a.md.docx", "pdf"),
        ];
        for (tool, src, to) in text {
            let inp = dir.join(src);
            if find(tool, &path).is_none() || !inp.exists() {
                println!("SKIP {tool} {src} -> {to}");
                continue;
            }
            let out = dir.join(format!("dirty-{src}.{to}"));
            convert(&inp, &out, &dirty).unwrap_or_else(|e| panic!("{tool} {src} -> {to}: {e}"));
            println!("OK   {tool} {src} -> {to} (dirty PATH): {} bytes", out.metadata().unwrap().len());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
