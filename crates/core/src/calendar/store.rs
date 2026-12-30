//! The calendar list (calendar.json: id, name, provider, never an address) and the secret addresses
//! (Windows Credential Manager, one target "mimi.calendar.<id>" each). Also the old single-address migration
//! and the events cache (calendar-cache.json: parsed events only) that keeps alarms working offline.

use super::CalEvent;
use super::link::{self, MAX_LEN};
use crate::ask::cred;
use crate::datafile::{self, Fail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

pub const MAX_CALENDARS: usize = 8;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    /// A Provider key ("google", "outlook", ...).
    pub provider: String,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Config {
    /// Old versions kept the one address here, in plain text. Read once, moved by `migrate`, never written back.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    ical_url: String,
    #[serde(default)]
    pub calendars: Vec<Entry>,
}

static DIR: OnceLock<PathBuf> = OnceLock::new();
/// One writer at a time: load, change and save happen under this lock.
static LOCK: Mutex<()> = Mutex::new(());

pub fn init(dir: PathBuf) {
    let _ = DIR.set(dir);
}

pub(super) fn file(name: &str) -> Option<PathBuf> {
    DIR.get().map(|d| d.join(name))
}

pub fn load() -> Config {
    load_checked().unwrap_or_default()
}

/// A missing file is an empty list; a file that does not parse is an error (a change must not overwrite it with an empty list,
/// and the reader must keep the alarms).
pub fn load_checked() -> Result<Config, String> {
    let Some(p) = file("calendar.json") else { return Ok(Config::default()) };
    load_from(&p)
}

const DAMAGED: &str = "The calendar list file is damaged.";

fn load_from(p: &std::path::Path) -> Result<Config, String> {
    let bak = p.with_extension("json.bak");
    // No main file (a sync tool or a cleaner took it): the good copy, not an empty list. A damaged copy alone does not
    // block a new list; a held one does.
    if matches!(p.try_exists(), Ok(false)) && bak.exists() {
        return read_config(&bak).or_else(|e| if e == DAMAGED { Ok(Config::default()) } else { Err(e) });
    }
    read_config(p).or_else(|e| {
        // Damaged main file: the last good copy (read only here; the next change saves it back). A held file may be newer: no copy.
        if e == DAMAGED && bak.exists() { read_config(&bak).map_err(|_| e) } else { Err(e) }
    })
}

fn read_config(p: &std::path::Path) -> Result<Config, String> {
    match std::fs::read_to_string(p) {
        Ok(t) => serde_json::from_str(&t).map_err(|_| DAMAGED.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => Err(DAMAGED.into()), // not UTF-8
        Err(_) => Err("The calendar list file could not be read.".into()),
    }
}

/// Temp file, flushed to disk, then renamed: a crash cannot leave half a file.
fn atomic_write(p: &std::path::Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    f.write_all(text.as_bytes()).and_then(|_| f.sync_all()).map_err(|e| e.to_string())?;
    drop(f);
    std::fs::rename(&tmp, p).map_err(|e| e.to_string())
}

/// Copies the current file to .bak, but only a good file without an old plain-text address (the copy must never hold it).
fn backup(p: &std::path::Path) {
    if p.exists() && read_config(p).is_ok_and(|c| c.ical_url.is_empty()) {
        let _ = std::fs::copy(p, p.with_extension("json.bak"));
    }
}

fn save(c: &Config) -> Result<(), String> {
    save_to(&file("calendar.json").ok_or("no config folder")?, c)
}

fn save_to(p: &std::path::Path, c: &Config) -> Result<(), String> {
    match read_config(p) {
        // A damaged file is replaced now: it is kept as .json.bad first (.bak is the last good copy). A copy, not a move:
        // if the write then fails, the main file stays and .bak is still used.
        // ponytail: one .bad copy; a later damaged file replaces it. Upgrade: number them, as todo_file.rs does.
        Err(e) if e == DAMAGED => {
            std::fs::copy(p, p.with_extension("json.bad")).map_err(|e| e.to_string())?;
        }
        Err(e) => return Err(e), // held since the load: not written over
        Ok(_) => {}
    }
    atomic_write(p, &serde_json::to_string_pretty(c).map_err(|e| e.to_string())?)?;
    // After the write: a copy that is one change old would bring back the list without the newest calendar.
    backup(p);
    Ok(())
}

impl Config {
    /// An old plain-text address that could not be moved yet (shown in the list as a failed calendar).
    pub fn legacy_pending(&self) -> bool {
        !self.ical_url.is_empty()
    }
}

pub fn clear_legacy() -> Result<(), String> {
    update(|c| {
        c.ical_url.clear();
        Ok(())
    })
}

/// Change the list under the lock and save it.
pub fn update<T>(f: impl FnOnce(&mut Config) -> Result<T, String>) -> Result<T, String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = load_checked()?;
    let out = f(&mut c)?;
    save(&c)?;
    Ok(out)
}

/// The id comes from the address, so the same address is never listed twice and a repeated migration finds its own entry.
pub fn id_for(url: &str) -> String {
    Sha256::digest(url.as_bytes()).iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// An id is 12 lowercase hex digits (it goes into a Credential Manager target name).
pub fn id_ok(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The id goes into a Credential Manager target name: only 12 hex digits are accepted.
fn target(id: &str) -> Result<String, String> {
    if id_ok(id) { Ok(format!("mimi.calendar.{id}")) } else { Err("Unknown calendar.".into()) }
}

pub fn save_url(id: &str, url: &str) -> Result<(), String> {
    cred::set_at(&target(id)?, url, MAX_LEN).map_err(|_| "Windows could not save the calendar link.".to_string())
}

pub fn get_url(id: &str) -> Option<String> {
    cred::get_at(&target(id).ok()?, MAX_LEN)
}

pub fn clear_url(id: &str) -> Result<(), String> {
    cred::clear_at(&target(id)?).map_err(|_| "Windows could not remove the calendar link.".to_string())
}

/// A feed's own name: no control characters and no invisible text-direction marks (they could fake another name); at most 40 characters.
pub fn clean_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() && !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(40).collect()
}

/// A name that no other calendar uses: "Google", then "Google 2".
pub fn unique_name(list: &[Entry], base: &str) -> String {
    let base = clean_name(base);
    let base = if base.trim().is_empty() { "Calendar".to_string() } else { base.trim().to_string() };
    let mut name = base.clone();
    let mut n = 2;
    while list.iter().any(|e| e.name == name) {
        name = format!("{base} {n}");
        n += 1;
    }
    name
}

/// Moves an old plain-text address into the credential store as the calendar "Calendar".
/// The file is rewritten by the caller only after the credential is saved, so a failure never loses the address.
/// Safe to run again: the entry id comes from the address. Returns true when `c` changed.
fn migrate(c: &mut Config, save_cred: &mut dyn FnMut(&str, &str) -> Result<(), String>) -> bool {
    if c.ical_url.is_empty() {
        return false;
    }
    // An address that cannot be used stays in place (it shows as a failed calendar the owner can remove); it is never dropped silently.
    let Ok(l) = link::parse_legacy(&c.ical_url) else { return false };
    {
        let id = id_for(&l.url);
        if save_cred(&id, &l.url).is_err() {
            return false; // keep the old field: the next start tries again
        }
        if !c.calendars.iter().any(|e| e.id == id) {
            c.calendars.push(Entry { id, name: unique_name(&c.calendars, "Calendar"), provider: l.provider.key().into() });
        }
    }
    c.ical_url.clear();
    true
}

/// At start: move an old address out of calendar.json.
pub fn migrate_at_start() {
    let _ = update(|c| {
        let mut save_cred = |id: &str, url: &str| save_url(id, url);
        migrate(c, &mut save_cred); // an unchanged list is saved again: harmless
        Ok(())
    });
}

pub type Cache = HashMap<String, Vec<CalEvent>>;

/// None: the file is there but cannot be read, so it must not be read as empty and saved over.
pub fn load_cache() -> Option<Cache> {
    file("calendar-cache.json").map_or_else(|| Some(Cache::new()), |p| load_cache_from(&p))
}

fn load_cache_from(p: &std::path::Path) -> Option<Cache> {
    match datafile::read::<Cache>(p) {
        Ok(c) => Some(c.unwrap_or_default()),
        Err(Fail::Damaged(_)) => datafile::keep(p).then(Cache::new), // kept as .json.bak before the new save
        Err(Fail::Held(_)) => None,
    }
}

/// false: the events on disk are old (they stay in memory and the next round saves again).
pub fn save_cache(c: &Cache) -> bool {
    file("calendar-cache.json").is_some_and(|p| serde_json::to_string(c).map_err(|e| e.to_string()).and_then(|t| atomic_write(&p, &t)).is_ok())
}

#[cfg(test)]
mod real; // ignored real-world check (MIMI_REAL_CAL=1)

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://calendar.google.com/calendar/ical/me%40example.com/private-0123456789abcdef0123456789abcdef/basic.ics";

    fn old(url: &str) -> Config {
        serde_json::from_str(&format!(r#"{{"ical_url":"{url}"}}"#)).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn a_held_list_is_not_replaced_by_the_older_copy() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = std::env::temp_dir().join(format!("mimi-cal-held-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("calendar.json");
        std::fs::write(&p, "{}").unwrap();
        std::fs::write(p.with_extension("json.bak"), "{}").unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(6).open(&p).unwrap();
        assert!(load_from(&p).is_err());
        drop(lock);
        std::fs::write(&p, "{broken").unwrap();
        assert!(load_from(&p).is_ok(), "a damaged file still uses the copy");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_missing_list_with_a_good_copy_is_not_empty() {
        let d = std::env::temp_dir().join(format!("mimi-cal-gone-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("calendar.json");
        std::fs::write(p.with_extension("json.bak"), r#"{"calendars":[{"id":"0123456789ab","name":"Work","provider":"google"}]}"#).unwrap();
        assert_eq!(load_from(&p).map(|c| c.calendars.len()), Ok(1));
        std::fs::write(p.with_extension("json.bak"), "{broken").unwrap();
        assert_eq!(load_from(&p).map(|c| c.calendars.len()), Ok(0), "a damaged copy alone does not block a new list");
        let _ = std::fs::remove_dir_all(d);
    }

    /// The copy is as new as the file: damage must not lose the calendar that was added last.
    #[test]
    fn the_copy_holds_the_newest_change() {
        let dir = std::env::temp_dir().join(format!("mimi-cal-new-{}", std::process::id()));
        let p = dir.join("calendar.json");
        let mut c = Config::default();
        save_to(&p, &c).unwrap();
        c.calendars.push(Entry { id: "0123456789ab".into(), name: "New".into(), provider: "google".into() });
        save_to(&p, &c).unwrap();
        std::fs::write(&p, "{broken").unwrap();
        assert_eq!(load_from(&p).map(|c| c.calendars.len()), Ok(1));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_damaged_list_is_kept_before_the_new_save() {
        let dir = std::env::temp_dir().join(format!("mimi-cal-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("calendar.json");
        std::fs::write(&p, "{broken").unwrap();
        save_to(&p, &Config::default()).unwrap();
        assert_eq!(std::fs::read_to_string(p.with_extension("json.bad")).unwrap(), "{broken");
        assert!(read_config(&p).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_held_cache_is_not_read_as_empty() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("mimi-cal-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("calendar-cache.json");
        std::fs::write(&p, r#"{"api":[{"id":"a","title":"Standup","at":5,"link":""}]}"#).unwrap();
        let lock = std::fs::OpenOptions::new().read(true).share_mode(2).open(&p).unwrap(); // others may write, but not read
        assert!(load_cache_from(&p).is_none(), "held is not empty");
        drop(lock);
        assert_eq!(load_cache_from(&p).map(|c| c["api"].len()), Some(1));
        std::fs::write(&p, "{broken").unwrap();
        assert!(load_cache_from(&p).is_some_and(|c| c.is_empty()));
        assert_eq!(std::fs::read_to_string(p.with_extension("json.bak")).unwrap(), "{broken");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migration_moves_the_address_and_is_repeatable() {
        let mut saved: Vec<(String, String)> = vec![];
        let mut c = old(URL);
        assert!(migrate(&mut c, &mut |id, u| {
            saved.push((id.into(), u.into()));
            Ok(())
        }));
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].1, URL);
        assert_eq!(c.calendars.len(), 1);
        assert_eq!((c.calendars[0].name.as_str(), c.calendars[0].provider.as_str()), ("Calendar", "google"));
        assert!(c.ical_url.is_empty());
        let json = serde_json::to_string(&c).unwrap();
        assert!(!json.contains("ical_url") && !json.contains("private-"), "the file must not hold the address");
        // A second run changes nothing.
        assert!(!migrate(&mut c, &mut |_, _| panic!("must not save again")));
        assert_eq!(c.calendars.len(), 1);
    }

    #[test]
    fn a_failed_save_keeps_the_old_address_and_a_retry_adds_one_entry() {
        let mut c = old(URL);
        assert!(!migrate(&mut c, &mut |_, _| Err("no".into())));
        assert!(!c.ical_url.is_empty() && c.calendars.is_empty());
        // The file write failed after the credential was saved: the same entry is not added twice.
        assert!(migrate(&mut c, &mut |_, _| Ok(())));
        c.ical_url = URL.into();
        assert!(migrate(&mut c, &mut |_, _| Ok(())));
        assert_eq!(c.calendars.len(), 1);
    }

    #[test]
    fn an_unusable_old_address_stays_and_a_port_address_migrates() {
        let mut c = old("http://example.com/a.ics");
        assert!(!migrate(&mut c, &mut |_, _| panic!("must not save")));
        assert!(c.calendars.is_empty() && !c.ical_url.is_empty(), "kept, not dropped");
        let mut c = old("https://example.com:8443/cal/a.ics");
        assert!(migrate(&mut c, &mut |_, _| Ok(())));
        assert_eq!((c.calendars.len(), c.calendars[0].provider.as_str()), (1, "other"));
    }

    #[test]
    fn the_backup_never_holds_an_old_plain_text_address() {
        let dir = std::env::temp_dir().join(format!("mimi-cal-bak-{}", std::process::id()));
        let (p, bak) = (dir.join("calendar.json"), dir.join("calendar.json.bak"));
        atomic_write(&p, r#"{"ical_url":"https://example.com/a.ics"}"#).unwrap();
        backup(&p);
        assert!(!bak.exists(), "no copy of a file that holds the address");
        atomic_write(&p, r#"{"calendars":[{"id":"0123456789ab","name":"A","provider":"icloud"}]}"#).unwrap();
        backup(&p);
        assert!(std::fs::read_to_string(&bak).unwrap().contains("icloud"));
        atomic_write(&p, "{ broken").unwrap();
        assert_eq!(read_config(&bak).unwrap().calendars.len(), 1); // the recovery source is good
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_damaged_file_is_an_error_not_an_empty_list() {
        let dir = std::env::temp_dir().join(format!("mimi-cal-test-{}", std::process::id()));
        let p = dir.join("calendar.json");
        assert!(read_config(&p).unwrap().calendars.is_empty()); // missing: empty
        atomic_write(&p, "{ not json").unwrap();
        assert!(read_config(&p).is_err());
        atomic_write(&p, r#"{"calendars":[]}"#).unwrap();
        assert!(read_config(&p).is_ok());
        assert!(!p.with_extension("tmp").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn new_files_read_and_old_files_without_a_list_read() {
        let c: Config = serde_json::from_str("{}").unwrap();
        assert!(c.calendars.is_empty());
        let c: Config = serde_json::from_str(r#"{"calendars":[{"id":"0123456789ab","name":"A","provider":"icloud"}]}"#).unwrap();
        assert_eq!(c.calendars[0].provider, "icloud");
    }

    #[test]
    fn ids_and_names() {
        let id = id_for(URL);
        assert!(id_ok(&id));
        assert_eq!(id, id_for(URL));
        assert_ne!(id, id_for("https://example.com/b.ics"));
        for bad in ["", "ABCDEF012345", "0123456789a", "0123456789abc", "../../x/y/zzz"] {
            assert!(!id_ok(bad), "{bad}");
        }
        let list = vec![Entry { id: id.clone(), name: "Google".into(), provider: "google".into() }];
        assert_eq!(unique_name(&list, "Google"), "Google 2");
        assert_eq!(unique_name(&list, "  \n "), "Calendar");
        assert_eq!(unique_name(&list, &"x".repeat(100)).len(), 40);
        assert_eq!(clean_name("Work\u{202e}gpj\u{200b}!"), "Workgpj!");
    }
}
