//! What the converter may never do: change or replace a file of the user, or leave a half-made one. Only made-up
//! files in a temp folder. Pictures only, so that no other program is needed (but ImageMagick, when the PC has it,
//! is tried on the damaged one).

use mimi_core::async_runtime::block_on;
use mimi_core::convert::{convert_file, convert_file_job};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("mimi-convsafe-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn picture(p: &Path) {
    image::RgbaImage::from_pixel(24, 16, image::Rgba([200, 100, 50, 255])).save_with_format(p, image::ImageFormat::Png).unwrap();
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

fn run(input: &Path, to: &str) -> Result<(String, u64), String> {
    block_on(convert_file(input.to_string_lossy().into_owned(), to.into()))
}

#[test]
fn an_existing_result_and_the_source_are_never_replaced() {
    let d = folder("keep");
    let src = d.join("a.png");
    picture(&src);
    let before = std::fs::read(&src).unwrap();
    std::fs::write(d.join("a.jpg"), "the user's own").unwrap();
    let (out, bytes) = run(&src, "jpg").unwrap();
    assert!(out.ends_with("a (2).jpg") && bytes > 0, "{out}");
    let (again, _) = run(&src, "jpg").unwrap();
    assert!(again.ends_with("a (3).jpg"), "{again}");
    assert_eq!(std::fs::read(d.join("a.jpg")).unwrap(), b"the user's own");
    assert_eq!(std::fs::read(&src).unwrap(), before);
    assert_eq!(names(&d), ["a (2).jpg", "a (3).jpg", "a.jpg", "a.png"]);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_locked_source_gives_an_error_and_no_file() {
    let d = folder("locked");
    let src = d.join("a.png");
    picture(&src);
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&src).unwrap();
    let err = run(&src, "jpg").unwrap_err();
    assert!(err.starts_with("Cannot open the file: ") || err == "That file is gone.", "{err}");
    drop(held);
    assert_eq!(names(&d), ["a.png"]);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_damaged_source_gives_an_error_and_no_file() {
    let d = folder("damaged");
    let src = d.join("broken.png");
    std::fs::write(&src, b"\x89PNG\r\n\x1a\nnot a picture").unwrap();
    assert!(run(&src, "jpg").is_err());
    assert_eq!(std::fs::read(&src).unwrap(), b"\x89PNG\r\n\x1a\nnot a picture");
    assert_eq!(names(&d), ["broken.png"]);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_stopped_job_leaves_nothing() {
    let d = folder("stop");
    let src = d.join("a.png");
    picture(&src);
    let stop = Arc::new(AtomicBool::new(true));
    let r = block_on(convert_file_job(src.to_string_lossy().into_owned(), "jpg".into(), stop));
    assert_eq!(r.unwrap_err(), "Cancelled.");
    assert_eq!(names(&d), ["a.png"]);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn long_russian_and_azerbaijani_names_work() {
    let d = folder("names");
    let long = "д".repeat(200);
    for (stem, shown) in [("Отчёт за май (копия)", None), ("Şəkil ğüöçıİ", None), ("odd [1] 100% *x", Some("odd [1] 100% x")), (long.as_str(), None)] {
        // A star cannot be in a Windows name.
        let stem = shown.unwrap_or(stem);
        let src = d.join(format!("{stem}.png"));
        picture(&src);
        let (out, _) = run(&src, "jpg").unwrap_or_else(|e| panic!("{stem}: {e}"));
        assert!(Path::new(&out).is_file() && out.ends_with(&format!("{stem}.jpg")), "{out}");
    }
    let _ = std::fs::remove_dir_all(d);
}
