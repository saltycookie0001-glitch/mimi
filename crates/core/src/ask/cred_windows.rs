//! Windows Credential Manager: generic credentials, kept for this user and protected with DPAPI.

use w62::Win32::Foundation::ERROR_NOT_FOUND;
use w62::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};
use w62::core::{PCWSTR, PWSTR};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn write(target: &str, key: &str) -> Result<(), String> {
    let (mut target, mut user) = (wide(target), wide("Mimi"));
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

/// The value saved under `target`, or None.
pub fn read(target: &str, max: usize) -> Option<String> {
    let target = wide(target);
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

pub fn has(target: &str) -> bool {
    let target = wide(target);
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

pub fn delete(target: &str) -> Result<(), String> {
    let target = wide(target);
    // SAFETY: plain call.
    match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
        Err(e) if e.code() != ERROR_NOT_FOUND.to_hresult() => Err("Windows could not remove the saved key.".into()),
        _ => Ok(()),
    }
}
