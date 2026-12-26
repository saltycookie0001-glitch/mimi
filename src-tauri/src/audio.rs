//! Reads the speaker output level (so Mimi can dance to the real sound) and changes the
//! Windows master volume. COM objects stay on this one thread; others talk to it by channel.

use crate::boost::{self, Ctl, Disk, Vol};
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, Sender};
use tauri::AppHandle;

pub enum AudioCmd {
    /// Change the volume by a step (-0.2..0.2); the new level (0..1, or -1) goes back.
    Step(f32, Sender<f32>),
    /// Read the level (0..1, or -1).
    Get(Sender<f32>),
    /// Set the level (0..1); the level that is now set (or -1) goes back.
    Set(f32, Sender<f32>),
    /// Make sure an alarm is heard: unmute and raise a low volume. Remembers the old state.
    Boost,
    /// Put back the volume and mute state that `Boost` changed. The sender (if any) is told when it is done (Exit waits for it).
    Restore(Option<Sender<()>>),
}

/// Puts the volume back and waits (at most `wait`) until the audio thread has done it: a tray Quit during a ring must not leave the boosted volume.
pub fn restore_blocking(wait: std::time::Duration) {
    let (ack, rx) = mpsc::channel();
    if let Some(tx) = TX.get() && tx.send(AudioCmd::Restore(Some(ack))).is_ok() {
        let _ = rx.recv_timeout(wait);
    }
}

static TX: OnceLock<Sender<AudioCmd>> = OnceLock::new();

pub fn send(cmd: AudioCmd) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(cmd);
    }
}

// async: Tauri runs it off the main thread, so a slow audio device cannot freeze the UI.
#[tauri::command]
pub async fn volume_step(delta: f32) -> Result<f32, String> {
    let (reply, rx) = mpsc::channel();
    TX.get().ok_or("audio not ready")?.send(AudioCmd::Step(delta.clamp(-0.2, 0.2), reply)).map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(1)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

// Test hook (debug or testhooks builds only; a release build has no such hook and always answers false): the page gives the siren,
// the small sounds and the greeting voice gain 0, and Rust does not boost the volume. Playback runs as usual, so a test can prove it in silence.
#[tauri::command]
pub fn test_mute() -> bool {
    hook!("MIMI_TEST_MUTE").is_some()
}

/// A level the slider may send: NaN becomes 0, the rest is held in 0..1.
fn clamp01(x: f32) -> f32 {
    if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) }
}

async fn ask(cmd: impl FnOnce(Sender<f32>) -> AudioCmd) -> Result<f32, String> {
    let (reply, rx) = mpsc::channel();
    TX.get().ok_or("audio not ready")?.send(cmd(reply)).map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(1)))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// The Windows master volume now (0..1, or -1 when there is no device).
#[tauri::command]
pub async fn volume_get() -> Result<f32, String> {
    ask(AudioCmd::Get).await
}

/// Set the Windows master volume (the Settings slider).
#[tauri::command]
pub async fn volume_set(level: f32) -> Result<f32, String> {
    ask(|r| AudioCmd::Set(clamp01(level), r)).await
}

#[cfg(windows)]
pub fn spawn(app: AppHandle) {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::{Duration, Instant};
    use tauri::{Emitter, Manager};
    use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

    // Reads the volume, lets the controller decide, then writes the disk record first and the device after.
    fn with_vol(dev: &Option<(IAudioMeterInformation, IAudioEndpointVolume)>, dir: &Option<std::path::PathBuf>, f: impl FnOnce(&mut Vol) -> Vec<Disk>) {
        let Some((_, v)) = dev.as_ref() else { return };
        // SAFETY: plain COM calls on a live endpoint-volume object.
        let read = unsafe { Vol { mute: v.GetMute().map(|m| m.as_bool()).unwrap_or(false), level: v.GetMasterVolumeLevelScalar().unwrap_or(1.0) } };
        let mut now = read;
        let acts = f(&mut now);
        if let Some(d) = dir {
            for act in &acts {
                if let Disk::Save(b) = act {
                    boost::save(d, b); // before the change: a crash must find the old state on disk
                }
            }
        }
        if now != read {
            // SAFETY: as above.
            unsafe {
                let _ = v.SetMute(now.mute, std::ptr::null());
                let _ = v.SetMasterVolumeLevelScalar(now.level, std::ptr::null());
            }
        }
        if let Some(d) = dir {
            for act in &acts {
                if *act == Disk::Clear {
                    boost::clear(d); // after the device write: a crash in between still finds the record
                }
            }
        }
    }

    let (tx, rx): (Sender<AudioCmd>, Receiver<AudioCmd>) = mpsc::channel();
    let _ = TX.set(tx);
    std::thread::spawn(move || {
        // SAFETY: COM is set up once for this thread before any COM call on it.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let Ok(en) = (unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) }) else {
            return eprintln!("mimi: no audio device enumerator");
        };
        // The default speaker can change (headphones plugged in), so get it again now and then.
        let open = || -> Option<(IAudioMeterInformation, IAudioEndpointVolume)> {
            // SAFETY: plain COM calls on a live enumerator.
            unsafe {
                let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
                Some((dev.Activate(CLSCTX_ALL, None).ok()?, dev.Activate(CLSCTX_ALL, None).ok()?))
            }
        };
        let mut dev = open();
        let mut opened = Instant::now();
        let mut last = 0.0f32;
        let quiet = hook!("MIMI_TEST_QUIET").is_some(); // test hook: the real sound must not change a CPU measurement
        let mute_test = hook!("MIMI_TEST_MUTE").is_some(); // test hook: no boost, the siren and the voice have gain 0 (page side), so a test can run playback silently
        let dir = app.path().app_config_dir().ok();
        // Mimi died mid-ring last time: boost.json holds the old state. The recovery runs before ANY command (boost.rs Ctl): a Boost that waited in the queue then sees the real volume.
        let mut ctl = Ctl::new(dir.as_deref().and_then(boost::load));
        loop {
            if !ctl.idle() {
                with_vol(&dev, &dir, |v: &mut Vol| ctl.tick(v)); // before any command
            }
            match rx.recv_timeout(Duration::from_millis(33)) {
                // SAFETY (all three arms): plain COM calls on a live endpoint-volume object.
                Ok(AudioCmd::Step(delta, reply)) => {
                    let lvl = dev.as_ref().and_then(|(_, v)| unsafe {
                        let next = (v.GetMasterVolumeLevelScalar().ok()? + delta).clamp(0.0, 1.0);
                        v.SetMasterVolumeLevelScalar(next, std::ptr::null()).ok()?;
                        Some(next)
                    });
                    let _ = reply.send(lvl.unwrap_or(-1.0));
                }
                Ok(AudioCmd::Get(reply)) => {
                    let _ = reply.send(dev.as_ref().and_then(|(_, v)| unsafe { v.GetMasterVolumeLevelScalar().ok() }).unwrap_or(-1.0));
                }
                Ok(AudioCmd::Set(level, reply)) => {
                    let lvl = dev.as_ref().and_then(|(_, v)| unsafe { v.SetMasterVolumeLevelScalar(level, std::ptr::null()).ok().map(|_| level) });
                    let _ = reply.send(lvl.unwrap_or(-1.0));
                }
                Ok(AudioCmd::Boost) => {
                    if !mute_test {
                        ctl.request_boost(); // works now, or when a device is back
                        with_vol(&dev, &dir, |v: &mut Vol| ctl.tick(v));
                    }
                }
                Ok(AudioCmd::Restore(ack)) => {
                    ctl.request_restore();
                    with_vol(&dev, &dir, |v: &mut Vol| ctl.tick(v)); // with no device the request stays (and boost.json with it): the next device or the next start puts the volume back
                    if let Some(ack) = ack {
                        let _ = ack.send(());
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if opened.elapsed() > Duration::from_secs(5) {
                let had = dev.is_some();
                dev = open();
                opened = Instant::now();
                if !had && dev.is_some() {
                    ctl.device_back();
                }
            }
            if !ctl.idle() {
                with_vol(&dev, &dir, |v: &mut Vol| ctl.tick(v)); // a recovery or a restore that waited for a device
            }
            // SAFETY: plain COM call on a live meter.
            let peak = dev.as_ref().and_then(|(m, _)| unsafe { m.GetPeakValue().ok() }).unwrap_or(0.0);
            let peak = if quiet { 0.0 } else { peak };
            let peak = (peak * 100.0).round() / 100.0;
            // Send only real changes; silence costs nothing after the first 0.
            if (peak - last).abs() >= 0.02 || (peak == 0.0 && last != 0.0) {
                let _ = app.emit("level", peak);
                last = peak;
            }
        }
    });
}

#[cfg(not(windows))]
pub fn spawn(_app: AppHandle) {}

#[cfg(test)]
mod tests {
    use super::clamp01;

    #[test]
    fn level_is_held_in_range() {
        assert_eq!(clamp01(-0.5), 0.0);
        assert_eq!(clamp01(1.7), 1.0);
        assert_eq!(clamp01(0.42), 0.42);
        assert_eq!(clamp01(f32::NAN), 0.0);
    }
}
