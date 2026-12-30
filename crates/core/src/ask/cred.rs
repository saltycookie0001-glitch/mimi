//! The API key lives only in Windows Credential Manager (generic credential "Mimi/ask-key", kept by
//! Windows for this user, protected with DPAPI). It is never written to a Mimi file, never returned
//! to the page and never logged; only net.rs reads it, to build the Authorization header.

/// Where the values are kept: Credential Manager, or a map in memory for tests (never a real entry).
#[cfg_attr(any(test, feature = "fake-creds"), path = "cred_fake.rs")]
#[cfg_attr(not(any(test, feature = "fake-creds")), path = "cred_windows.rs")]
mod store;

const TARGET: &str = "Mimi/ask-key";
/// A key is visible ASCII only (no spaces, no line breaks: it goes into a header) and short.
pub const MAX_KEY: usize = 400;

pub fn key_ok(k: &str) -> bool {
    !k.is_empty() && k.len() <= MAX_KEY && k.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

/// Set once by a host that keeps its calendar logins apart from the installed Mimi (the native dev build).
static SPACE: std::sync::OnceLock<&str> = std::sync::OnceLock::new();

/// "" keeps the installed Mimi's names ("mimi.google.*", "mimi.calendar.*"). The first call counts.
pub fn set_calendar_space(prefix: &'static str) {
    let _ = SPACE.set(prefix);
}

/// The Google and calendar targets get the host's prefix; the Ask key does not.
fn spaced(prefix: &str, target: &str) -> String {
    if target.starts_with("mimi.google.") || target.starts_with("mimi.calendar.") { format!("{prefix}{target}") } else { target.to_owned() }
}

fn named(target: &str) -> String {
    spaced(SPACE.get().copied().unwrap_or_default(), target)
}

pub fn set(key: &str) -> Result<(), String> {
    if !key_ok(key) {
        return Err("The key looks wrong: visible letters, digits and symbols only (no spaces), up to 400 characters.".into());
    }
    set_at(TARGET, key, MAX_KEY)
}

/// Saves one visible-ASCII secret under its own Credential Manager target (the Google login uses this too).
pub fn set_at(target: &str, key: &str, max: usize) -> Result<(), String> {
    if key.is_empty() || key.len() > max || !key.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return Err("The value looks wrong.".into());
    }
    store::write(&named(target), key)
}

/// The saved key, or None. Only ask.rs (snapshot) calls this.
pub fn get() -> Option<String> {
    get_at(TARGET, MAX_KEY)
}

/// The value saved under `target`, or None.
pub fn get_at(target: &str, max: usize) -> Option<String> {
    store::read(&named(target), max)
}

/// Is a key saved? Does not copy the key.
pub fn present() -> bool {
    present_at(TARGET)
}

pub fn present_at(target: &str) -> bool {
    store::has(&named(target))
}

/// Removes the key. "Not saved" is fine; any other failure is an error (the caller must not go on as if it was gone).
pub fn clear() -> Result<(), String> {
    clear_at(TARGET)
}

pub fn clear_at(target: &str) -> Result<(), String> {
    store::delete(&named(target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_rules() {
        assert!(key_ok("sk-abc_DEF.123"));
        for bad in ["", "a b", "a\nb", "é", &"x".repeat(401)] {
            assert!(!key_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn dev_and_test_names_never_reach_an_entry_of_the_installed_mimi() {
        let theirs = ["mimi.google.client_id", "mimi.google.client_secret", "mimi.google.refresh_token", "mimi.calendar.0123456789ab"];
        for prefix in ["mimi-dev.", "mimi-test."] {
            for target in theirs {
                let ours = spaced(prefix, target);
                assert!(!ours.starts_with("mimi.") && !theirs.contains(&ours.as_str()), "{ours}");
            }
        }
        assert!(theirs.iter().all(|t| spaced("", t) == *t), "a release keeps the names");
        assert_eq!(spaced("mimi-dev.", TARGET), TARGET);
    }

    #[test]
    fn tests_use_the_store_in_memory() {
        const { assert!(store::FAKE) };
        set_at("test.only", "abc", 10).unwrap();
        assert_eq!((get_at("test.only", 10).as_deref(), present_at("test.only")), (Some("abc"), true));
        clear_at("test.only").unwrap();
        assert!(!present_at("test.only"));
    }
}
