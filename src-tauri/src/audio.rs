//! Reads the speaker output level (so Mimi can dance to the real sound) and changes the
//! Windows master volume. COM objects stay on this one thread; others talk to it by channel.

use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, Sender};
use tauri::AppHandle;

pub enum AudioCmd {
    /// Change the volume by a step (-0.2..0.2); the new level (0..1, or -1) goes back.
    Step(f32, Sender<f32>),
    /// Make sure an alarm is heard: unmute and raise a low volume. Remembers the old state.
    Boost,
    /// Put back the volume and mute state that `Boost` changed.
    Restore,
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

#[cfg(windows)]
pub fn spawn(app: AppHandle) {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::{Duration, Instant};
    use tauri::Emitter;
    use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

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
        let mut saved: Option<(bool, f32)> = None; // (mute, level) before an alarm boost
        loop {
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
                Ok(AudioCmd::Boost) => {
                    if let (Some((_, v)), None) = (dev.as_ref(), saved) {
                        unsafe {
                            let (mute, lvl) = (v.GetMute().map(|b| b.as_bool()).unwrap_or(false), v.GetMasterVolumeLevelScalar().unwrap_or(1.0));
                            if mute || lvl < 0.5 {
                                saved = Some((mute, lvl));
                                let _ = v.SetMute(false, std::ptr::null());
                                let _ = v.SetMasterVolumeLevelScalar(lvl.max(0.6), std::ptr::null());
                            }
                        }
                    }
                }
                Ok(AudioCmd::Restore) => {
                    if let (Some((_, v)), Some((mute, lvl))) = (dev.as_ref(), saved.take()) {
                        unsafe {
                            let _ = v.SetMasterVolumeLevelScalar(lvl, std::ptr::null());
                            let _ = v.SetMute(mute, std::ptr::null());
                        }
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if opened.elapsed() > Duration::from_secs(5) {
                dev = open();
                opened = Instant::now();
            }
            // SAFETY: plain COM call on a live meter.
            let peak = dev.as_ref().and_then(|(m, _)| unsafe { m.GetPeakValue().ok() }).unwrap_or(0.0);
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
