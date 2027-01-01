//! Reads the speaker output level (so Mimi can dance to the real sound) and changes the
//! Windows master volume. COM objects stay on this one thread; others talk to it by channel.

use crate::boost::{self, Ctl, Disk, Vol};
use crate::events::Emit;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

/// The mark on every volume change that Mimi makes, so that the listener (mimi-shell volume.rs) can leave it out.
pub const OWN_CONTEXT: u128 = 0x6d69_6d69_766f_6c75_6d65_0000_0000_0001;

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
    if let Some(tx) = TX.get()
        && tx.send(AudioCmd::Restore(Some(ack))).is_ok()
    {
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
pub async fn volume_step(delta: f32) -> Result<f32, String> {
    let (reply, rx) = mpsc::channel();
    TX.get().ok_or("audio not ready")?.send(AudioCmd::Step(delta.clamp(-0.2, 0.2), reply)).map_err(|e| e.to_string())?;
    crate::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(1))).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

// Test hook (debug or testhooks builds only; a release build has no such hook and always answers false): the page gives the siren,
// the small sounds and the greeting voice gain 0, and Rust does not boost the volume. Playback runs as usual, so a test can prove it in silence.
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
    crate::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(1))).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

/// The Windows master volume now (0..1, or -1 when there is no device).
pub async fn volume_get() -> Result<f32, String> {
    ask(AudioCmd::Get).await
}

/// Set the Windows master volume (the Settings slider).
pub async fn volume_set(level: f32) -> Result<f32, String> {
    ask(|r| AudioCmd::Set(clamp01(level), r)).await
}

fn level(emit: &Emit, peak: f32) {
    crate::events::send(emit, "level", &peak);
}

/// The made-up peak of step `n` of a test run: 0..1 in uneven jumps.
fn made_up_peak(n: u32) -> f32 {
    (n.wrapping_mul(37) % 101) as f32 / 100.0
}

/// Does the host use the "level" events? Without them the thread sleeps long at rest.
static METER: AtomicBool = AtomicBool::new(true);

pub fn meter(on: bool) {
    METER.store(on, Ordering::Relaxed);
}

/// How long the thread waits for a command: short while the level is sent or a boost or restore is at work.
fn pause(meter: bool, idle: bool) -> Duration {
    if meter || !idle { Duration::from_millis(33) } else { Duration::from_secs(5) }
}

#[cfg(windows)]
pub fn spawn(dir: &Path, emit: Emit) {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::{Duration, Instant};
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
        let own = windows::core::GUID::from_u128(OWN_CONTEXT);
        if now != read {
            // SAFETY: as above.
            unsafe {
                let _ = v.SetMute(now.mute, &own);
                let _ = v.SetMasterVolumeLevelScalar(now.level, &own);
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
    let dir = dir.to_path_buf();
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
        let mut made_up = hook!("MIMI_TEST_LEVEL").map(|_| 0u32); // test hook: a level that changes at each step; the speaker's is not read
        let mute_test = hook!("MIMI_TEST_MUTE").is_some(); // test hook: no boost, the siren and the voice have gain 0 (page side), so a test can run playback silently
        let dir = Some(dir);
        // Mimi died mid-ring last time: boost.json holds the old state. The recovery runs before ANY command (boost.rs Ctl): a Boost that waited in the queue then sees the real volume.
        let mut ctl = Ctl::new(dir.as_deref().and_then(boost::load));
        loop {
            if !ctl.idle() {
                with_vol(&dev, &dir, |v: &mut Vol| ctl.tick(v)); // before any command
            }
            let got = rx.recv_timeout(pause(METER.load(Ordering::Relaxed), ctl.idle()));
            // Before the command: after a long sleep it must not work on a speaker that is gone.
            if opened.elapsed() > Duration::from_secs(5) {
                let had = dev.is_some();
                dev = open();
                opened = Instant::now();
                if !had && dev.is_some() {
                    ctl.device_back();
                }
            }
            match got {
                // SAFETY (all three arms): plain COM calls on a live endpoint-volume object.
                Ok(AudioCmd::Step(delta, reply)) => {
                    let lvl = dev.as_ref().and_then(|(_, v)| unsafe {
                        let next = (v.GetMasterVolumeLevelScalar().ok()? + delta).clamp(0.0, 1.0);
                        v.SetMasterVolumeLevelScalar(next, &windows::core::GUID::from_u128(OWN_CONTEXT)).ok()?;
                        Some(next)
                    });
                    let _ = reply.send(lvl.unwrap_or(-1.0));
                }
                Ok(AudioCmd::Get(reply)) => {
                    let _ = reply.send(dev.as_ref().and_then(|(_, v)| unsafe { v.GetMasterVolumeLevelScalar().ok() }).unwrap_or(-1.0));
                }
                Ok(AudioCmd::Set(level, reply)) => {
                    let lvl = dev.as_ref().and_then(|(_, v)| unsafe { v.SetMasterVolumeLevelScalar(level, &windows::core::GUID::from_u128(OWN_CONTEXT)).ok().map(|_| level) });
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
            if !ctl.idle() {
                with_vol(&dev, &dir, |v: &mut Vol| ctl.tick(v)); // a recovery or a restore that waited for a device
            }
            if !METER.load(Ordering::Relaxed) {
                continue;
            }
            let peak = match &mut made_up {
                Some(step) => {
                    *step = step.wrapping_add(1);
                    made_up_peak(*step)
                }
                // SAFETY: plain COM call on a live meter.
                None => dev.as_ref().and_then(|(m, _)| unsafe { m.GetPeakValue().ok() }).unwrap_or(0.0),
            };
            let peak = if quiet && made_up.is_none() { 0.0 } else { peak };
            let peak = (peak * 100.0).round() / 100.0;
            // Send only real changes; silence costs nothing after the first 0.
            if (peak - last).abs() >= 0.02 || (peak == 0.0 && last != 0.0) {
                level(&emit, peak);
                last = peak;
            }
        }
    });
}

#[cfg(not(windows))]
pub fn spawn(_dir: &Path, _emit: Emit) {}

#[cfg(test)]
mod tests {
    use super::{clamp01, level, pause};
    use std::time::Duration;

    #[test]
    fn the_thread_sleeps_long_only_at_rest_with_nobody_on_the_level() {
        assert_eq!(pause(false, true), Duration::from_secs(5));
        for (meter, idle) in [(true, true), (true, false), (false, false)] {
            assert_eq!(pause(meter, idle), Duration::from_millis(33));
        }
    }

    #[test]
    fn emits_level_with_the_f32_text() {
        let (emit, seen) = crate::events::recorder();
        level(&emit, 0.07); // never spawn() here: it can change the system volume
        assert_eq!(seen(), ["level 0.07"]);
    }

    #[test]
    fn level_is_held_in_range() {
        assert_eq!(clamp01(-0.5), 0.0);
        assert_eq!(clamp01(1.7), 1.0);
        assert_eq!(clamp01(0.42), 0.42);
        assert_eq!(clamp01(f32::NAN), 0.0);
    }
}
