//! The store of tests (cfg(test), and the "fake-creds" feature of the app's tests): a map in memory. Nothing here
//! reaches Windows Credential Manager.

use std::collections::BTreeMap;
use std::sync::Mutex;

#[cfg(test)]
pub const FAKE: bool = true;

static MAP: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

fn map() -> std::sync::MutexGuard<'static, BTreeMap<String, String>> {
    MAP.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn write(target: &str, value: &str) -> Result<(), String> {
    map().insert(target.to_owned(), value.to_owned());
    Ok(())
}

pub fn read(target: &str, max: usize) -> Option<String> {
    map().get(target).filter(|v| v.len() <= max).cloned()
}

pub fn has(target: &str) -> bool {
    map().contains_key(target)
}

pub fn delete(target: &str) -> Result<(), String> {
    map().remove(target);
    Ok(())
}
