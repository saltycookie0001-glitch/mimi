//! Files from the phone also go to the owner's Desktop (ponytail: always the Desktop; upgrade path: a Settings choice of folder).
use super::recv::reserve;
use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};

/// The real Desktop folder; OneDrive can move it, so Windows is asked instead of using a fixed path.
#[cfg(windows)]
pub fn desktop_dir() -> Option<PathBuf> {
    use w62::Win32::UI::Shell::{FOLDERID_Desktop, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    let p = unsafe { SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None) }.ok()?;
    let s = unsafe { p.to_string() }.ok();
    unsafe { w62::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _)) };
    s.map(PathBuf::from).filter(|d| d.is_dir())
}

#[cfg(not(windows))]
pub fn desktop_dir() -> Option<PathBuf> {
    None
}

fn part_name() -> String {
    let mut r = [0u8; 8];
    let _ = getrandom::fill(&mut r);
    format!(".{}.mimi-part", r.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// Copies `src` into `desk` under `name` ("name (2).ext" when taken). A .mimi-part file is written first and renamed,
/// so a half file never shows. The source is only read.
pub fn copy_to(desk: &Path, src: &Path, name: &str) -> io::Result<PathBuf> {
    let part = desk.join(part_name());
    let mut out = OpenOptions::new().write(true).create_new(true).open(&part)?;
    let copied = std::fs::File::open(src).and_then(|mut f| io::copy(&mut f, &mut out)).and_then(|_| out.sync_all());
    drop(out);
    let done = copied.and_then(|_| reserve(desk, name)).and_then(|dest| match std::fs::rename(&part, &dest) {
        Ok(()) => Ok(dest),
        Err(e) => {
            let _ = std::fs::remove_file(&dest); // the empty reserved file
            Err(e)
        }
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let mut r = [0u8; 4];
        let _ = getrandom::fill(&mut r);
        let d = std::env::temp_dir().join(format!("mimi-desk-{tag}-{:02x}{:02x}{:02x}{:02x}", r[0], r[1], r[2], r[3]));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn hostile_names_stay_in_desk() {
        use super::super::recv::sanitise;
        let (shelf, desk) = (tmp("shelf2"), tmp("desk2"));
        let src = shelf.join("a.txt");
        std::fs::write(&src, b"abc").unwrap();
        let long = "x".repeat(300) + ".txt";
        for raw in ["..\\x.txt", "../x.txt", "C:\\x.txt", "a/b.txt", "CON.txt", "..", "a\\..\\..\\y.txt", long.as_str()] {
            let Some(name) = sanitise(raw) else { continue };
            assert!(name.len() <= 120 && !name.contains(['/', '\\', ':']), "{raw:?} -> {name:?}");
            let dest = copy_to(&desk, &src, &name).unwrap();
            assert_eq!(dest.parent().unwrap(), desk.as_path(), "{raw:?} escaped");
            assert!(dest.canonicalize().unwrap().starts_with(desk.canonicalize().unwrap()));
        }
        assert_eq!(std::fs::read_dir(&shelf).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&shelf);
        let _ = std::fs::remove_dir_all(&desk);
    }

    #[test]
    fn copy_clash_no_part_and_source_kept() {
        let (shelf, desk) = (tmp("shelf"), tmp("desk"));
        let src = shelf.join("a.txt");
        std::fs::write(&src, b"abc").unwrap();
        let a = copy_to(&desk, &src, "a.txt").unwrap();
        let b = copy_to(&desk, &src, "a.txt").unwrap();
        assert_eq!(a.file_name().unwrap(), "a.txt");
        assert_eq!(b.file_name().unwrap(), "a (2).txt");
        assert_eq!(std::fs::read(&b).unwrap(), b"abc");
        let left: Vec<String> = std::fs::read_dir(&desk).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left.len(), 2, "no part file left: {left:?}");
        assert!(left.iter().all(|n| !n.ends_with(".mimi-part")));
        assert_eq!(std::fs::read(&src).unwrap(), b"abc", "the shelf file is untouched");
        assert_eq!(std::fs::read_dir(&shelf).unwrap().count(), 1);
        // A missing source leaves nothing behind.
        assert!(copy_to(&desk, &shelf.join("none.txt"), "n.txt").is_err());
        assert_eq!(std::fs::read_dir(&desk).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&shelf);
        let _ = std::fs::remove_dir_all(&desk);
    }
}
