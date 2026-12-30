//! A data file that cannot be loaded is never replaced. A damaged file is kept as .json.bak before anything is written;
//! a file that another program holds is read again, and nothing is written until that works.

use serde::de::DeserializeOwned;
use std::io::Write;
use std::path::Path;

pub enum Fail {
    /// The read failed (locked, no access): the content may be good.
    Held(String),
    /// Read, but not UTF-8 JSON of the right shape.
    Damaged(String),
}

/// Ok(None): no file. One try, no wait: the callers hold their data lock.
pub fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, Fail> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|e| Fail::Damaged(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Fail::Held(e.to_string())),
    }
}

/// Writes a temp file and flushes it to disk: the rename that follows must not reach the disk before the content.
pub fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// The read at start: a held file gets one more try (OneDrive or a scanner may hold it for a moment).
pub fn read_at_start<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, Fail> {
    match read(path) {
        Err(Fail::Held(_)) => {
            std::thread::sleep(std::time::Duration::from_millis(200));
            read(path)
        }
        other => other,
    }
}

// ponytail: a later damaged file replaces the older .bak. Upgrade: number the copies, as todo_file.rs does.
/// Moves a damaged file to .json.bak. false: it is still in place, so do not write over it.
pub fn keep(path: &Path) -> bool {
    matches!(path.try_exists(), Ok(false)) || std::fs::rename(path, path.with_extension("json.bak")).is_ok()
}
