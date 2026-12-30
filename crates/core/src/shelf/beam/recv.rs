//! Files from the phone: names, limits and the write to disk (.beam-<random>.part first, then a rename).
use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const MAX_FILE: u64 = 200 * 1024 * 1024;
pub const MAX_SESSION: u64 = 1024 * 1024 * 1024;
/// Space that must stay free after a file lands.
const KEEP_FREE: u64 = 256 * 1024 * 1024;

/// Programs and scripts: a phone must not drop these on the shelf, where a double click would run them.
const BLOCKED: &[&str] = &[
    "exe",
    "msi",
    "bat",
    "cmd",
    "ps1",
    "lnk",
    "scr",
    "js",
    "vbs",
    "hta",
    "jar",
    "com",
    "pif",
    "reg",
    "vbe",
    "jse",
    "wsf",
    "wsh",
    "url",
    "scf",
    "cpl",
    "msc",
    "inf",
    "msp",
    "chm",
    "iso",
    "docm",
    "xlsm",
    "dll",
    "cab",
    "msix",
    "appx",
    "application",
    "appref-ms",
    "diagcab",
    "ps2",
    "psm1",
    "wsc",
    "sct",
    "py",
    "xll",
    "dotm",
    "pptm",
    "xlam",
    "rdp",
    "vhd",
    "vhdx",
    "img",
    "svg",
    "html",
    "htm",
    "settingcontent-ms",
    "library-ms",
    "search-ms",
    "searchconnector-ms",
    "ps1xml",
    "psc1",
    "pyw",
    "xbap",
    "shs",
    "appinstaller",
    "msixbundle",
    "appxbundle",
    "mht",
    "mhtml",
    "xhtml",
    "theme",
    "themepack",
    "ade",
    "adp",
    "mdb",
    "ocx",
    "sys",
    "jnlp",
];
const RESERVED: [&str; 22] =
    ["con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9"];

/// A safe file name from what the phone sent, or None (empty, or a blocked type).
pub fn sanitise(raw: &str) -> Option<String> {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String =
        last.chars().filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c) && !matches!(*c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')).collect();
    let clean = clean.trim_matches(|c| c == '.' || c == ' ').to_string();
    if clean.is_empty() {
        return None;
    }
    let (stem, ext) = match clean.rfind('.') {
        Some(i) if i > 0 => (&clean[..i], &clean[i + 1..]),
        _ => (clean.as_str(), ""),
    };
    let ext_l = ext.to_ascii_lowercase();
    if BLOCKED.contains(&ext_l.as_str()) {
        return None;
    }
    let ext: String = ext.chars().take(16).collect();
    let dot = if ext.is_empty() { 0 } else { ext.chars().count() + 1 };
    let mut stem: String = stem.chars().take(100usize.saturating_sub(dot).max(1)).collect();
    stem = stem.trim_matches(|c| c == '.' || c == ' ').to_string();
    if stem.is_empty() {
        stem = "file".into();
    }
    // CON.txt is reserved too: the part before the first dot decides.
    let first = stem.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_lowercase();
    if RESERVED.contains(&first.as_str()) {
        stem.insert(0, '_');
    }
    let name = if ext.is_empty() { stem } else { format!("{stem}.{ext}") };
    // Names the shelf keeps for itself: "<id>.t.jpg" is a thumbnail, so "x.t.jpg" becomes "x_t.jpg".
    let l = name.to_ascii_lowercase();
    let name = if l.ends_with(".t.jpg") { format!("{}_t{}", &name[..name.len() - 6], &name[name.len() - 4..]) } else { name };
    Some(if l.starts_with("index.json") { format!("Phone {name}") } else { name })
}

/// Creates an empty file for the final name (name, then "name (2).ext" ... like shelf.rs add_image). The part file is renamed over it.
pub fn reserve(dir: &Path, name: &str) -> io::Result<PathBuf> {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 1..1000 {
        let candidate = if n == 1 { name.to_string() } else { format!("{stem} ({n}){ext}") };
        match OpenOptions::new().write(true).create_new(true).open(dir.join(&candidate)) {
            Ok(_) => return Ok(dir.join(candidate)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("too many files with that name"))
}

#[derive(Debug, PartialEq)]
pub enum Refuse {
    /// 413
    TooBig,
    /// 507
    NoSpace,
}

/// Counts bytes promised in this session. Reserve before reading, give back when a transfer fails.
pub struct Quota {
    used: AtomicU64,
    pub file_max: u64,
    pub session_max: u64,
}

impl Quota {
    pub fn new(file_max: u64, session_max: u64) -> Self {
        Quota { used: AtomicU64::new(0), file_max, session_max }
    }

    /// `free` is the free space of the target drive (None when unknown).
    pub fn take(&self, len: u64, free: Option<u64>) -> Result<(), Refuse> {
        if len > self.file_max {
            return Err(Refuse::TooBig);
        }
        if free.is_some_and(|f| len.saturating_add(KEEP_FREE) > f) {
            return Err(Refuse::NoSpace);
        }
        // try_update: two uploads at once can never pass the limit together.
        self.used.try_update(Ordering::SeqCst, Ordering::SeqCst, |u| u.checked_add(len).filter(|t| *t <= self.session_max)).map(|_| ()).map_err(|_| Refuse::TooBig)
    }

    pub fn give_back(&self, len: u64) {
        self.used.fetch_sub(len, Ordering::SeqCst);
    }
}

#[cfg(windows)]
pub fn free_bytes(dir: &Path) -> Option<u64> {
    use w62::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use w62::core::HSTRING;
    let mut free = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir.as_os_str()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

#[cfg(not(windows))]
pub fn free_bytes(_: &Path) -> Option<u64> {
    None
}

fn part_name() -> String {
    let mut r = [0u8; 8];
    let _ = getrandom::fill(&mut r);
    format!(".beam-{}.part", r.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// Copies exactly `len` bytes from `body` into dir/<name>. A short or failed read removes everything.
/// Returns the final path.
pub fn store(dir: &Path, name: &str, len: u64, body: &mut impl Read) -> io::Result<PathBuf> {
    let part = dir.join(part_name());
    let mut f = OpenOptions::new().write(true).create_new(true).open(&part)?;
    let copied = io::copy(&mut body.take(len), &mut f).and_then(|n| f.flush().map(|_| n));
    drop(f);
    let done = match copied {
        Ok(n) if n == len => reserve(dir, name).and_then(|dest| match std::fs::rename(&part, &dest) {
            Ok(()) => Ok(dest),
            Err(e) => {
                let _ = std::fs::remove_file(&dest); // the empty reserved file
                Err(e)
            }
        }),
        Ok(_) => Err(io::ErrorKind::UnexpectedEof.into()),
        Err(e) => Err(e),
    };
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_table() {
        let long = format!("{}.jpeg", "x".repeat(300));
        let table: Vec<(&str, Option<String>)> = vec![
            ("photo.jpg", Some("photo.jpg".into())),
            ("C:\\Users\\x\\..\\evil.png", Some("evil.png".into())),
            ("../../a/b.txt", Some("b.txt".into())),
            ("a<b>c:d\"e|f?g*.txt", Some("abcdefg.txt".into())),
            ("  ..name.. ", Some("name".into())),
            ("tab\tnew\nline.pdf", Some("tabnewline.pdf".into())),
            ("CON", Some("_CON".into())),
            ("nul.txt", Some("_nul.txt".into())),
            ("Lpt3.tar.gz", Some("_Lpt3.tar.gz".into())),
            ("console.txt", Some("console.txt".into())),
            ("setup.EXE", None),
            ("a.msi", None),
            ("a.bat", None),
            ("a.cmd", None),
            ("a.ps1", None),
            ("a.lnk", None),
            ("a.scr", None),
            ("a.js", None),
            ("a.vbs", None),
            ("a.hta", None),
            ("a.jar", None),
            ("a.com", None),
            ("a.pif", None),
            ("a.ISO", None),
            ("a.dll", None),
            ("a.SVG", None),
            ("a.html", None),
            ("a.appref-ms", None),
            ("a.vhdx", None),
            ("photo\u{202E}gpj.exe", None),
            ("a.exe.", None),
            ("a.exe ", None),
            ("a:b.exe", None),
            ("a.EXE\u{200B}", None),
            ("a.settingcontent-ms", None),
            ("a.LIBRARY-MS", None),
            ("a.mhtml", None),
            ("a.theme", None),
            ("a.sys", None),
            ("a.jnlp", None),
            ("a\u{200B}b\u{FEFF}.txt", Some("ab.txt".into())),
            ("CON .a.txt", Some("_CON .a.txt".into())),
            ("a.exe.txt", Some("a.exe.txt".into())),
            ("", None),
            ("...", None),
            ("/", None),
            ("\u{412}\u{430}\u{43d}\u{44f}.png", Some("\u{412}\u{430}\u{43d}\u{44f}.png".into())),
            ("index.json", Some("Phone index.json".into())),
            ("a.t.jpg", Some("a_t.jpg".into())),
            ("x.T.JPG", Some("x_t.JPG".into())),
            (".beam-1.part", Some("beam-1.part".into())),
            (".gitignore", Some("gitignore".into())),
        ];
        for (raw, want) in table {
            assert_eq!(sanitise(raw), want, "{raw:?}");
        }
        let s = sanitise(&long).unwrap();
        assert_eq!(s.chars().count(), 100);
        assert!(s.ends_with(".jpeg"));
    }

    #[test]
    fn quota_limits() {
        let q = Quota::new(200, 500);
        assert_eq!(q.take(201, None), Err(Refuse::TooBig));
        assert_eq!(q.take(100, Some(100 + KEEP_FREE - 1)), Err(Refuse::NoSpace));
        assert!(q.take(200, Some(u64::MAX)).is_ok());
        assert!(q.take(200, None).is_ok());
        assert_eq!(q.take(101, None), Err(Refuse::TooBig), "session full");
        q.give_back(200);
        assert!(q.take(101, None).is_ok());
        assert_eq!(Quota::new(MAX_FILE, MAX_SESSION).take(MAX_FILE + 1, None), Err(Refuse::TooBig));
        assert_eq!(Quota::new(u64::MAX, MAX_SESSION).take(MAX_SESSION + 1, None), Err(Refuse::TooBig));
    }

    fn tmp(tag: &str) -> PathBuf {
        let mut r = [0u8; 4];
        let _ = getrandom::fill(&mut r);
        let d = std::env::temp_dir().join(format!("mimi-beam-{tag}-{:02x}{:02x}{:02x}{:02x}", r[0], r[1], r[2], r[3]));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn store_clash_counter_and_short_body() {
        let d = tmp("store");
        let a = store(&d, "a.txt", 3, &mut &b"abc"[..]).unwrap();
        let b = store(&d, "a.txt", 3, &mut &b"xyz"[..]).unwrap();
        assert_eq!(a.file_name().unwrap(), "a.txt");
        assert_eq!(b.file_name().unwrap(), "a (2).txt");
        assert_eq!(std::fs::read(&b).unwrap(), b"xyz");
        assert!(store(&d, "c.txt", 10, &mut &b"abc"[..]).is_err());
        let left: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left.len(), 2, "no .part left: {left:?}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
