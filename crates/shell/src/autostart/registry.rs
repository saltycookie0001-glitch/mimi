//! The few registry calls autostart.rs needs, behind a trait so that tests use a map.

use w62::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use w62::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_BINARY, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyW, RegDeleteKeyValueW, RegGetValueW, RegOpenKeyExW,
    RegSetValueExW,
};
use w62::core::PCWSTR;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Root {
    User,
    Machine,
}

pub trait Registry {
    fn string(&self, root: Root, key: &str, name: &str) -> Option<String>;
    fn bytes(&self, root: Root, key: &str, name: &str) -> Option<Vec<u8>>;
    /// Makes the key when it is missing.
    fn set_string(&self, root: Root, key: &str, name: &str, value: &str) -> Result<(), String>;
    /// Does nothing when the key is missing.
    fn set_bytes_if_key(&self, root: Root, key: &str, name: &str, value: &[u8]) -> Result<(), String>;
    /// A missing value is not an error.
    fn delete(&self, root: Root, key: &str, name: &str) -> Result<(), String>;
}

pub struct WinRegistry;

fn hive(root: Root) -> HKEY {
    match root {
        Root::User => HKEY_CURRENT_USER,
        Root::Machine => HKEY_LOCAL_MACHINE,
    }
}

fn read(root: Root, key: &str, name: &str, kind: w62::Win32::System::Registry::REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let (key, name) = (crate::wide(key), crate::wide(name));
    let mut size = 0u32;
    // SAFETY: NUL-ended names; the first call asks for the size, the second writes at most that many bytes.
    unsafe {
        if RegGetValueW(hive(root), PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), kind, None, None, Some(&mut size)) != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        (RegGetValueW(hive(root), PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), kind, None, Some(buf.as_mut_ptr().cast()), Some(&mut size)) == ERROR_SUCCESS).then(|| {
            buf.truncate(size as usize);
            buf
        })
    }
}

fn write(key: HKEY, name: &str, kind: w62::Win32::System::Registry::REG_VALUE_TYPE, data: &[u8]) -> Result<(), String> {
    let name = crate::wide(name);
    // SAFETY: an open key; it is closed here.
    unsafe {
        let r = RegSetValueExW(key, PCWSTR(name.as_ptr()), None, kind, Some(data));
        let _ = RegCloseKey(key);
        if r == ERROR_SUCCESS { Ok(()) } else { Err(format!("registry write failed: {}", r.0)) }
    }
}

impl Registry for WinRegistry {
    fn string(&self, root: Root, key: &str, name: &str) -> Option<String> {
        let b = read(root, key, name, RRF_RT_REG_SZ)?;
        let u: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
        Some(String::from_utf16_lossy(&u))
    }
    fn bytes(&self, root: Root, key: &str, name: &str) -> Option<Vec<u8>> {
        read(root, key, name, RRF_RT_REG_BINARY)
    }
    fn set_string(&self, root: Root, key: &str, name: &str, value: &str) -> Result<(), String> {
        let path = crate::wide(key);
        let mut h = HKEY::default();
        // SAFETY: NUL-ended path, valid out-pointer.
        let r = unsafe { RegCreateKeyW(hive(root), PCWSTR(path.as_ptr()), &mut h) };
        if r != ERROR_SUCCESS {
            return Err(format!("registry key failed: {}", r.0));
        }
        let data: Vec<u8> = crate::wide(value).iter().flat_map(|c| c.to_le_bytes()).collect();
        write(h, name, REG_SZ, &data)
    }
    fn set_bytes_if_key(&self, root: Root, key: &str, name: &str, value: &[u8]) -> Result<(), String> {
        let path = crate::wide(key);
        let mut h = HKEY::default();
        // SAFETY: NUL-ended path, valid out-pointer.
        let r = unsafe { RegOpenKeyExW(hive(root), PCWSTR(path.as_ptr()), None, KEY_SET_VALUE, &mut h) };
        match r {
            ERROR_SUCCESS => write(h, name, REG_BINARY, value),
            ERROR_FILE_NOT_FOUND => Ok(()),
            _ => Err(format!("registry key failed: {}", r.0)),
        }
    }
    fn delete(&self, root: Root, key: &str, name: &str) -> Result<(), String> {
        let (key, name) = (crate::wide(key), crate::wide(name));
        // SAFETY: NUL-ended names.
        let r = unsafe { RegDeleteKeyValueW(hive(root), PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr())) };
        if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(format!("registry delete failed: {}", r.0)) }
    }
}
