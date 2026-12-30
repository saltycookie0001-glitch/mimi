//! Small PC status for Mimi: is the internet up (and Wi-Fi or cable), and the battery of the
//! Bluetooth headphones that are the default sound output right now.

use crate::events::{Emit, send};
use serde::Serialize;
use std::sync::Mutex;

/// Last state sent, for a page that (re)loads after the events went out.
static LAST: Mutex<(Option<Net>, Option<Headphones>)> = Mutex::new((None, None));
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
    /// Inferred, see `track`: the level rose lately.
    pub charging: bool,
}

fn say_net(emit: &Emit, net: &Net) {
    send(emit, "net", net);
}

fn say_headphones(emit: &Emit, headphones: &Option<Headphones>) {
    send(emit, "headphones", headphones);
}

/// What the poll loop remembers about the last reading, to infer charging.
#[derive(Clone, Debug, PartialEq)]
struct Track {
    name: String,
    last: u8,
    /// Polls since the level last rose.
    idle: u8,
    charging: bool,
}

/// Windows gives no charging state for Bluetooth headphones (no DEVPKEY; classic Hands-Free
/// reports the level only), so charging is inferred: a rise of 2 points or more between two polls
/// sets it; 2 polls without a rise clear it. A new device name starts over.
// ponytail: headphones that report coarse steps show "charging" for about 40 s after each step.
// Upgrade: read the GATT Battery Power State (0x2A1A) for BLE (LE Audio) headphones.
fn track(prev: Option<&Track>, name: &str, battery: u8) -> Track {
    let mk = |idle, charging| Track { name: name.into(), last: battery, idle, charging };
    match prev.filter(|p| p.name == name) {
        Some(p) if battery >= p.last.saturating_add(2) => mk(0, true),
        Some(p) if p.charging => mk(p.idle + 1, p.idle + 1 < 2),
        _ => mk(0, false),
    }
}

#[cfg(windows)]
pub fn spawn(emit: Emit) {
    use std::time::{Duration, Instant};
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    std::thread::spawn(move || {
        // SAFETY: COM/WinRT is set up once for this thread before any call on it.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (mut net, mut hp): (Option<Net>, Option<Option<Headphones>>) = (None, None);
        let mut hp_at = Instant::now() - Duration::from_secs(60);
        let mut tr: Option<Track> = None;
        loop {
            let now = read_net();
            if net.as_ref() != Some(&now) {
                say_net(&emit, &now);
                if let Ok(mut l) = LAST.lock() {
                    l.0 = Some(now.clone());
                }
                net = Some(now);
            }
            // Headphone batteries change slowly and the device query costs more: every 20 s.
            if hp_at.elapsed() >= Duration::from_secs(20) {
                hp_at = Instant::now();
                let mut now = read_headphones();
                tr = now.as_mut().map(|h| {
                    let t = track(tr.as_ref(), &h.name, h.battery);
                    h.charging = t.charging;
                    t
                });
                if hp.as_ref() != Some(&now) {
                    say_headphones(&emit, &now);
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

/// A Bluetooth device node that reports a battery level.
#[derive(Clone, Debug, PartialEq)]
struct Cand {
    container: Vec<u8>,
    /// Friendly name of the node, e.g. "MAJOR V Hands-Free AG".
    name: String,
    battery: u8,
}

/// Picks the headphones: the device that shares the default speaker's container (the physical
/// headphones) wins; if the default output is something else (a USB DAC, a monitor), the first
/// device whose container also owns an audio endpoint (render or capture) is used, so a keyboard
/// or mouse with a battery is never shown.
fn pick(cands: Vec<Cand>, default_box: Option<&[u8]>, audio_boxes: &[Vec<u8>]) -> Option<Headphones> {
    let best = default_box.and_then(|b| cands.iter().find(|c| c.container == b)).or_else(|| cands.iter().find(|c| audio_boxes.contains(&c.container)))?;
    // "MAJOR V Hands-Free AG" -> "MAJOR V"
    // ponytail: the suffix is cut only in its English form; other languages keep the full
    // device name. Upgrade: read the name of the BTHENUM\DEV_ parent device instead.
    let name = best.name.split(" Hands-Free").next().unwrap_or(&best.name).trim().to_string();
    Some(Headphones { name, battery: best.battery.min(100), charging: false })
}

/// The id of the default speaker. The calling thread has COM.
#[cfg(windows)]
pub fn default_speaker() -> Option<String> {
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};

    // SAFETY: plain COM calls; the id string is freed with CoTaskMemFree as the API asks.
    unsafe {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let id = en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?.GetId().ok()?;
        let s = id.to_string().ok();
        CoTaskMemFree(Some(id.0 as _));
        s
    }
}

/// Container of the default speaker, if there is one.
#[cfg(windows)]
fn default_box() -> Option<Vec<u8>> {
    let endpoint = default_speaker()?;
    dev::container(dev::locate(&format!("SWD\\MMDEVAPI\\{endpoint}"))?)
}

/// Every present Bluetooth node with a battery level, matched to the default speaker by container
/// (works in any Windows language).
#[cfg(windows)]
fn read_headphones() -> Option<Headphones> {
    use windows::Win32::Devices::Properties::DEVPKEY_Device_FriendlyName;

    let mut cands = Vec::new();
    for en in ["BTHENUM", "BTHLE"] {
        for id in dev::ids(en) {
            let Some(inst) = dev::locate(&id) else { continue };
            let Some(container) = dev::container(inst) else { continue };
            let Some(&battery) = dev::prop(inst, &dev::BATTERY).and_then(|b| b.first().copied()).as_ref() else { continue };
            cands.push(Cand { container, name: dev::text(inst, &DEVPKEY_Device_FriendlyName), battery });
        }
    }
    // Containers of all present audio endpoints (SWD\\MMDEVAPI = render and capture).
    let audio: Vec<Vec<u8>> = dev::ids("SWD\\MMDEVAPI").into_iter().filter_map(|id| dev::container(dev::locate(&id)?)).collect();
    pick(cands, default_box().as_deref(), &audio)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_net_and_headphones() {
        let (emit, seen) = crate::events::recorder();
        say_net(&emit, &Net { online: true, kind: "wifi".into() });
        say_headphones(&emit, &Some(Headphones { name: "MAJOR V".into(), battery: 80, charging: false }));
        say_headphones(&emit, &None);
        assert_eq!(seen(), [r#"net {"online":true,"kind":"wifi"}"#, r#"headphones {"name":"MAJOR V","battery":80,"charging":false}"#, "headphones null"]);
    }

    fn c(b: u8, name: &str, battery: u8) -> Cand {
        Cand { container: vec![b; 16], name: name.into(), battery }
    }

    #[test]
    fn matching_container_wins() {
        let list = vec![c(1, "Keyboard", 90), c(2, "MAJOR V Hands-Free AG", 56)];
        let hp = pick(list, Some(&[2u8; 16]), &[]).unwrap();
        assert_eq!((hp.name.as_str(), hp.battery), ("MAJOR V", 56));
    }

    #[test]
    fn fallback_only_takes_audio_devices() {
        let list = vec![c(1, "Keyboard", 90), c(2, "Buds", 40), c(3, "Other", 10)];
        let audio = [vec![2u8; 16], vec![3u8; 16]];
        assert_eq!(pick(list.clone(), Some(&[9u8; 16]), &audio).unwrap().name, "Buds");
        assert_eq!(pick(list.clone(), None, &audio).unwrap().battery, 40);
        // no audio device at all: a keyboard is not headphones
        assert!(pick(list, None, &[]).is_none());
    }

    #[test]
    fn empty_list_is_none_and_battery_is_capped() {
        assert!(pick(vec![], Some(&[1u8; 16]), &[]).is_none());
        assert_eq!(pick(vec![c(1, "X", 250)], None, &[vec![1u8; 16]]).unwrap().battery, 100);
    }

    #[test]
    fn charging_is_inferred_from_a_rise() {
        let t0 = track(None, "A", 50);
        assert!(!t0.charging);
        let t1 = track(Some(&t0), "A", 51); // +1 is not enough
        assert!(!t1.charging);
        let t2 = track(Some(&t1), "A", 53); // +2
        assert!(t2.charging);
        let t3 = track(Some(&t2), "A", 53); // 1st poll without a rise
        assert!(t3.charging);
        let t4 = track(Some(&t3), "A", 53); // 2nd: cleared
        assert!(!t4.charging);
        let t5 = track(Some(&t2), "A", 56); // a rise keeps it on and restarts the count
        assert!(t5.charging && t5.idle == 0);
        assert!(!track(Some(&t2), "B", 90).charging); // a new device starts over
    }
}

#[cfg(not(windows))]
pub fn spawn(_app: Emit) {}
