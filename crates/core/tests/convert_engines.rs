//! The same promises with real engines (FFmpeg, Pandoc). Ignored: they need the programs.
//! Run: cargo test -p mimi-core --test convert_engines -- --ignored

use mimi_core::async_runtime::block_on;
use mimi_core::convert::convert_file_job;
use mimi_core::convert_setup::{find, fresh_path};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mimi-conveng-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

fn run(input: &Path, to: &str, stop: Arc<AtomicBool>) -> Result<(String, u64), String> {
    block_on(convert_file_job(input.to_string_lossy().into_owned(), to.into(), stop))
}

#[test]
#[ignore = "needs FFmpeg"]
fn a_video_can_be_stopped_and_a_damaged_one_makes_nothing() {
    let ff = find("ffmpeg", &fresh_path()).expect("ffmpeg");
    let d = folder("video");
    let src = d.join("Отчёт film.mp4");
    let made = std::process::Command::new(&ff).args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=1280x720:rate=30:duration=90"]).arg(&src).status().unwrap();
    assert!(made.success());
    let size = std::fs::metadata(&src).unwrap().len();
    let stop = Arc::new(AtomicBool::new(false));
    let later = stop.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        later.store(true, Ordering::SeqCst);
    });
    let began = Instant::now();
    assert_eq!(run(&src, "webm", stop), Err("Cancelled.".into()));
    assert!(began.elapsed() < Duration::from_secs(10), "{:?}", began.elapsed());
    assert_eq!(names(&d), ["Отчёт film.mp4"]);
    assert_eq!(std::fs::metadata(&src).unwrap().len(), size);
    // Then a whole one, next to an existing result.
    std::fs::write(d.join("Отчёт film.mp3"), "the user's own").unwrap();
    let audio = d.join("tone.wav");
    assert!(std::process::Command::new(&ff).args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "sine=duration=1"]).arg(&audio).status().unwrap().success());
    std::fs::write(d.join("tone.mp3"), "the user's own").unwrap();
    let (out, bytes) = run(&audio, "mp3", Arc::default()).unwrap();
    assert!(out.ends_with("tone (2).mp3") && bytes > 0, "{out}");
    assert_eq!(std::fs::read(d.join("tone.mp3")).unwrap(), b"the user's own");
    let broken = d.join("broken.mp4");
    std::fs::write(&broken, "not a video").unwrap();
    let before = names(&d);
    let err = run(&broken, "gif", Arc::default()).unwrap_err();
    assert!(!err.is_empty(), "{err}");
    assert_eq!(names(&d), before);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
#[ignore = "needs Pandoc"]
fn a_damaged_document_makes_nothing_and_a_good_one_converts() {
    let d = folder("doc");
    std::fs::write(d.join("broken.docx"), "not a zip").unwrap();
    assert!(run(&d.join("broken.docx"), "html", Arc::default()).is_err());
    assert_eq!(names(&d), ["broken.docx"]);
    std::fs::write(d.join("Şəkil qeydləri.md"), "# Salam\n").unwrap();
    let (out, _) = run(&d.join("Şəkil qeydləri.md"), "html", Arc::default()).unwrap();
    assert!(std::fs::read_to_string(out).unwrap().contains("Salam"));
    let _ = std::fs::remove_dir_all(d);
}
