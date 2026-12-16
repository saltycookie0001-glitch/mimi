//! Small PC status for Mimi: is the internet up (and Wi-Fi or cable), and the battery of the
//! Bluetooth headphones that are the default sound output right now.

use serde::Serialize;
use std::sync::Mutex;
use tauri::AppHandle;

/// Last state sent, for a page that (re)loads after the events went out.
static LAST: Mutex<(Option<Net>, Option<Headphones>)> = Mutex::new((None, None));

#[tauri::command]
pub fn status_now() -> (Option<Net>, Option<Headphones>) {
    LAST.lock().map(|l| l.clone()).unwrap_or_default()
}

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Net {
    pub online: bool,
    /// "wifi", "wired" or "" (no network at all).
    pub kind: String,
}

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Headphones {
    pub name: String,
    /// 0..100
    pub battery: u8,
}

#[cfg(windows)]
pub fn spawn(app: AppHandle) {
    use std::time::{Duration, Instant};
    use tauri::Emitter;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    std::thread::spawn(move || {
        // SAFETY: COM/WinRT is set up once for this thread before any call on it.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (mut net, mut hp): (Option<Net>, Option<Option<Headphones>>) = (None, None);
        let mut hp_at = Instant::now() - Duration::from_secs(60);
        loop {
            let now = read_net();
            if net.as_ref() != Some(&now) {
                let _ = app.emit("net", &now);
                if let Ok(mut l) = LAST.lock() {
                    l.0 = Some(now.clone());
                }
                net = Some(now);
            }
            // Headphone batteries change slowly and the device query costs more: every 20 s.
            if hp_at.elapsed() >= Duration::from_secs(20) {
                hp_at = Instant::now();
                let now = read_headphones();
                if hp.as_ref() != Some(&now) {
                    let _ = app.emit("headphones", &now);
                    if let Ok(mut l) = LAST.lock() {
                        l.1 = now.clone();
                    }
                    hp = Some(now);
                }
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

/// Windows' own internet check (the same one the taskbar icon uses).
// ponytail: trusts the Windows connectivity check (NCSI); it can need up to a minute to notice
// a dead line behind a working router. Upgrade: also send a small HTTPS probe when it says online.
#[cfg(windows)]
fn read_net() -> Net {
    use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
    let Ok(p) = NetworkInformation::GetInternetConnectionProfile() else {
        return Net { online: false, kind: String::new() };
    };
    let online = p.GetNetworkConnectivityLevel().map(|l| l == NetworkConnectivityLevel::InternetAccess).unwrap_or(false);
    let kind = if p.IsWlanConnectionProfile().unwrap_or(false) { "wifi" } else { "wired" };
    Net { online, kind: kind.into() }
}

#[cfg(windows)]
mod dev {
    use windows::Win32::Devices::DeviceAndDriverInstallation::*;
    use windows::Win32::Devices::Properties::*;
    use windows::Win32::Foundation::DEVPROPKEY;
    use windows::core::{GUID, PCWSTR};

    /// Battery level that Windows shows in Settings > Bluetooth.
    pub const BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5), pid: 2 };

    pub fn prop(inst: u32, key: &DEVPROPKEY) -> Option<Vec<u8>> {
        let (mut ty, mut size) = (DEVPROPTYPE::default(), 0u32);
        // SAFETY: the first call only asks for the size; the second gets a buffer of that size.
        unsafe {
            let _ = CM_Get_DevNode_PropertyW(inst, key, &mut ty, None, &mut size, 0);
            if size == 0 || size > 4096 {
                return None;
            }
            let mut buf = vec![0u8; size as usize];
            if CM_Get_DevNode_PropertyW(inst, key, &mut ty, Some(buf.as_mut_ptr()), &mut size, 0) != CR_SUCCESS {
                return None;
            }
            buf.truncate(size as usize);
            Some(buf)
        }
    }

    pub fn text(inst: u32, key: &DEVPROPKEY) -> String {
        let b = prop(inst, key).unwrap_or_default();
        let w: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|&c| c != 0).collect();
        String::from_utf16_lossy(&w)
    }

    pub fn container(inst: u32) -> Option<Vec<u8>> {
        prop(inst, &DEVPKEY_Device_ContainerId).filter(|b| b.len() == 16)
    }

    pub fn locate(id: &str) -> Option<u32> {
        let w: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
        let mut inst = 0u32;
        // SAFETY: `w` is a NUL-terminated device instance id that lives for the call.
        let ok = unsafe { CM_Locate_DevNodeW(&mut inst, PCWSTR(w.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) } == CR_SUCCESS;
        ok.then_some(inst)
    }

    /// Device instance ids of present devices under one enumerator ("BTHENUM", "BTHLE").
    pub fn ids(enumerator: &str) -> Vec<String> {
        let f: Vec<u16> = enumerator.encode_utf16().chain(Some(0)).collect();
        let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
        let mut len = 0u32;
        // SAFETY: size query, then a buffer of that size; `f` lives for both calls.
        unsafe {
            if CM_Get_Device_ID_List_SizeW(&mut len, PCWSTR(f.as_ptr()), flags) != CR_SUCCESS || len == 0 {
                return vec![];
            }
            let mut buf = vec![0u16; len as usize];
            if CM_Get_Device_ID_ListW(PCWSTR(f.as_ptr()), &mut buf, flags) != CR_SUCCESS {
                return vec![];
            }
            buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
        }
    }
}

/// The default speaker and a Bluetooth device with a battery level share one "container"
/// (the physical headphones), so matching on it works in any Windows language.
#[cfg(windows)]
fn read_headphones() -> Option<Headphones> {
    use windows::Win32::Devices::Properties::DEVPKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};

    // SAFETY: plain COM calls; the id string is freed with CoTaskMemFree as the API asks.
    let endpoint = unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let id = en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?.GetId().ok()?;
        let s = id.to_string().ok();
        CoTaskMemFree(Some(id.0 as _));
        s?
    };
    let speaker = dev::locate(&format!("SWD\\MMDEVAPI\\{endpoint}"))?;
    let box_id = dev::container(speaker)?;
    for en in ["BTHENUM", "BTHLE"] {
        for id in dev::ids(en) {
            let Some(inst) = dev::locate(&id) else { continue };
            if dev::container(inst).as_deref() != Some(&box_id[..]) {
                continue;
            }
            let Some(&battery) = dev::prop(inst, &dev::BATTERY).and_then(|b| b.first().copied()).as_ref() else { continue };
            // "MAJOR V Hands-Free AG" -> "MAJOR V"
            // ponytail: the suffix is cut only in its English form; other languages keep the full
            // device name. Upgrade: read the name of the BTHENUM\DEV_ parent device instead.
            let full = dev::text(inst, &DEVPKEY_Device_FriendlyName);
            let name = full.split(" Hands-Free").next().unwrap_or(&full).trim().to_string();
            return Some(Headphones { name, battery: battery.min(100) });
        }
    }
    None
}

#[cfg(not(windows))]
pub fn spawn(_app: AppHandle) {}
