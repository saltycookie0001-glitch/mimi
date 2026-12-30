//! The API key lives only in Windows Credential Manager (generic credential "Mimi/ask-key", kept by
//! Windows for this user, protected with DPAPI). It is never written to a Mimi file, never returned
//! to the page and never logged; only net.rs reads it, to build the Authorization header.

use w62::Win32::Foundation::ERROR_NOT_FOUND;
use w62::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};
use w62::core::{PCWSTR, PWSTR};

const TARGET: &str = "Mimi/ask-key";
/// A key is visible ASCII only (no spaces, no line breaks: it goes into a header) and short.
pub const MAX_KEY: usize = 400;

pub fn key_ok(k: &str) -> bool {
    !k.is_empty() && k.len() <= MAX_KEY && k.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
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
    let (mut target, mut user) = (wide(&crate::trial::target(target)), wide("Mimi"));
    let mut blob = key.as_bytes().to_vec();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        UserName: PWSTR(user.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: every pointer in `cred` points at a buffer that lives until the call returns; Windows copies them.
    let res = unsafe { CredWriteW(&cred, 0) };
    blob.fill(0); // do not leave the key in this copy
    res.map_err(|_| "Windows could not save the key.".to_string())
}

/// The saved key, or None. Only ask.rs (snapshot) calls this.
pub fn get() -> Option<String> {
    get_at(TARGET, MAX_KEY)
}

/// The value saved under `target`, or None.
pub fn get_at(target: &str, max: usize) -> Option<String> {
    let target = wide(&crate::trial::target(target));
    let mut out: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: Windows fills `out` with a block that CredFree releases; the blob is copied before that.
    unsafe {
        CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut out).ok()?;
        let c = &*out;
        let size = c.CredentialBlobSize as usize;
        let key = (!c.CredentialBlob.is_null() && size <= max)
            .then(|| std::slice::from_raw_parts(c.CredentialBlob, size).to_vec())
            .and_then(|b| String::from_utf8(b).ok())
            .filter(|k| !k.is_empty() && k.bytes().all(|b| (0x21..=0x7e).contains(&b)));
        if !c.CredentialBlob.is_null() && size <= max {
            std::ptr::write_bytes(c.CredentialBlob, 0, size); // wipe Windows' copy before it is freed
        }
        CredFree(out as *const _);
        key
    }
}

/// Is a key saved? Does not copy the key.
pub fn present() -> bool {
    present_at(TARGET)
}

pub fn present_at(target: &str) -> bool {
    let target = wide(&crate::trial::target(target));
    let mut out: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: Windows fills `out` on success; it is freed at once, unread.
    unsafe {
        if CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut out).is_err() {
            return false;
        }
        CredFree(out as *const _);
    }
    true
}

/// Removes the key. "Not saved" is fine; any other failure is an error (the caller must not go on as if it was gone).
pub fn clear() -> Result<(), String> {
    clear_at(TARGET)
}

pub fn clear_at(target: &str) -> Result<(), String> {
    let target = wide(&crate::trial::target(target));
    // SAFETY: plain call.
    match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
        Err(e) if e.code() != ERROR_NOT_FOUND.to_hresult() => Err("Windows could not remove the saved key.".into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::key_ok;

    #[test]
    fn key_rules() {
        assert!(key_ok("sk-abc_DEF.123"));
        for bad in ["", "a b", "a\nb", "é", &"x".repeat(401)] {
            assert!(!key_ok(bad), "{bad:?}");
        }
    }
}
