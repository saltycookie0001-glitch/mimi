//! Tells the host when the system volume is changed by someone else (the taskbar, keys, another app). Windows calls
//! us: nothing is polled. Read only: this module never changes the volume or the mute.
//! `on` gets the level (0 to 1) on this module's thread and must only queue.

use mimi_core::audio::OWN_CONTEXT;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};
use w62::Win32::Foundation::PROPERTYKEY;
use w62::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl};
use w62::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, eConsole, eRender,
};
use w62::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use w62::core::{GUID, PCWSTR, Result, implement};

enum Msg {
    /// The level, and whether Mimi made the change.
    Level(f32, bool),
    /// Another speaker is the default one.
    Device,
}

#[implement(IAudioEndpointVolumeCallback)]
struct Changes(Sender<Msg>);

impl IAudioEndpointVolumeCallback_Impl for Changes_Impl {
    // Windows asks that this returns at once and calls nothing of the endpoint.
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        // SAFETY: Windows passes a valid structure for the length of this call, or null.
        if let Some(d) = unsafe { data.as_ref() } {
            let _ = self.0.send(Msg::Level(d.fMasterVolume, d.guidEventContext == GUID::from_u128(OWN_CONTEXT)));
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct Devices(Sender<Msg>);

impl IMMNotificationClient_Impl for Devices_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole {
            let _ = self.0.send(Msg::Device);
        }
        Ok(())
    }

    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Whole percent, to tell a change of the level from a mute or a change too small to show.
fn percent(level: f32) -> u32 {
    (level.clamp(0.0, 1.0) * 100.0).round() as u32
}

/// True: this is news. `last` follows every change, also Mimi's own.
fn news(last: &AtomicU32, level: f32, ours: bool) -> bool {
    last.swap(percent(level), Ordering::Relaxed) != percent(level) && !ours
}

/// The default speaker and our ear on it.
fn listen(devices: &IMMDeviceEnumerator, tx: &Sender<Msg>, last: &AtomicU32) -> Result<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)> {
    // SAFETY: plain COM calls on a live enumerator.
    unsafe {
        let endpoint: IAudioEndpointVolume = devices.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
        // The level of this speaker now: a change of speaker is no change of the volume.
        last.store(percent(endpoint.GetMasterVolumeLevelScalar()?), Ordering::Relaxed);
        let ear: IAudioEndpointVolumeCallback = Changes(tx.clone()).into();
        endpoint.RegisterControlChangeNotify(&ear)?;
        Ok((endpoint, ear))
    }
}

/// One thread for the life of the process; it sleeps until Windows says something.
pub fn spawn(on: impl Fn(f32) + Send + 'static) {
    std::thread::spawn(move || {
        // SAFETY: COM is set up once for this thread before any COM call on it.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (tx, rx) = channel();
        // SAFETY: a plain COM creation.
        let devices: IMMDeviceEnumerator = match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
            Ok(d) => d,
            Err(e) => return eprintln!("mimi: no volume listener: {e}"),
        };
        let client: IMMNotificationClient = Devices(tx.clone()).into();
        // SAFETY: the client lives as long as this thread, which never ends.
        if let Err(e) = unsafe { devices.RegisterEndpointNotificationCallback(&client) } {
            eprintln!("mimi: speaker changes are not watched: {e}");
        }
        let last = AtomicU32::new(u32::MAX);
        let mut ear = listen(&devices, &tx, &last).ok();
        for msg in &rx {
            match msg {
                Msg::Level(level, ours) => {
                    if news(&last, level, ours) {
                        on(level);
                    }
                }
                Msg::Device => {
                    if let Some((endpoint, old)) = ear.take() {
                        // SAFETY: the pair registered in `listen`.
                        let _ = unsafe { endpoint.UnregisterControlChangeNotify(&old) };
                    }
                    ear = listen(&devices, &tx, &last).ok();
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_change_of_the_level_by_someone_else_is_news() {
        let last = AtomicU32::new(40);
        // Mute alone, a repeat.
        assert!(!news(&last, 0.40, false));
        assert!(news(&last, 0.42, false));
        // Mimi's own boost and restore.
        assert!(!news(&last, 0.80, true) && !news(&last, 0.80, false));
        assert!(!news(&last, 0.42, true));
    }
}
