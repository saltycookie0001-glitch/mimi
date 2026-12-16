//! Runs the engine for one conversion (the Rust port of convert.py's run(), call() and run_lo()).
//! Paths go to the engine as separate arguments, never through a shell. Everything an engine
//! writes while it works (LibreOffice profile, Pandoc's middle file, error text) lives in one
//! temp folder that is removed at the end. Call this from a worker thread: it blocks.

use super::pics;
use super::route::{build_cmd, choose, ext, lo_cmd, Engine};
use crate::convert_setup::{find, has_latex, hidden, label};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A private temp folder, removed when dropped.
struct Tmp(PathBuf);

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
        let dir = std::env::temp_dir().join(format!("mimi-conv-{}-{n}", std::process::id()));
        std::fs::create_dir(&dir).map_err(|e| e.to_string())?; // never a folder that already exists
        Ok(Tmp(dir))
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
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(100)),
            _ => break None,
        }
    };
    let Some(status) = status else {
        let _ = hidden(Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()])).output();
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("Engine timed out after {secs} s."));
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
            let cmd = build_cmd(engine, &exe, inp, out).ok_or("No command.")?;
            call(cmd, path, tmp, if engine == Engine::Ffmpeg { 600 } else { 120 }, "The conversion failed.")?;
            // Only a new, non-empty file counts as success.
            if out.metadata().is_ok_and(|m| m.is_file() && m.len() > 0) { Ok(()) } else { Err("The conversion made no file.".into()) }
        }
    }
}

/// Converts `inp` to `out`: a file the caller made (convert.rs reserves the name with create_new),
/// which is removed again when the conversion fails. `path` is the PATH the engines run with.
pub fn convert(inp: &Path, out: &Path, path: &str) -> Result<(), String> {
    let tmp = Tmp::new()?;
    let r = work(inp, out, path, &tmp);
    if r.is_err() {
        let _ = std::fs::remove_file(out); // no half-written file next to the user's original
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let cases = [("pandoc", "a.md", "docx"), ("pandoc", "a.md", "html"), ("imagemagick", "a.png", "ico"), ("imagemagick", "a.png", "pdf"),
            ("ffmpeg", "a.mov", "mp4"), ("ffmpeg", "a.mov", "gif"), ("ffmpeg", "a.mov", "png"), ("libreoffice", "a.csv", "xlsx"), ("libreoffice", "a.md", "pdf"), ("libreoffice", "a.txt", "pdf")];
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
        let text = [("pandoc", "a.txt", "md"), ("pandoc", "a.md", "txt"), ("pandoc", "a.txt", "html"), ("pandoc", "out-a.md.docx", "md"),
            ("pandoc", "out-a.md.html", "txt"), ("libreoffice", "out-a.md.docx", "txt"), ("libreoffice", "out-a.md.docx", "pdf")];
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
