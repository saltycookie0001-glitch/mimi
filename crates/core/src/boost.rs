//! The alarm volume boost, remembered on disk. Audio raises a low or muted volume while an alarm rings (audio.rs).
//! If Mimi dies mid-ring, the owner would be left with the loud volume, so the old state is written first (boost.json in the app folder)
//! and put back at the next start. A volume that the owner changed after the boost is never touched: that is detected by comparing
//! the volume now with the volume the boost set. What cannot be told: a change that landed exactly on the boosted value, or one made and undone.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How close two volume readings must be to count as the same (the sound card rounds the level).
const SAME: f32 = 0.02;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Boost {
    /// Mute and level before the boost.
    pub mute: bool,
    pub level: f32,
    /// The level the boost set (it also unmuted).
    pub set: f32,
}

/// True when the volume is still what the boost made it (unmuted, at the boosted level): the owner has not touched it, so the old state may come back.
pub fn should_restore(b: &Boost, now_mute: bool, now_level: f32) -> bool {
    !now_mute && (now_level - b.set).abs() <= SAME
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join("boost.json")
}

pub fn save(dir: &Path, b: &Boost) {
    let _ = std::fs::create_dir_all(dir);
    if let Ok(json) = serde_json::to_string(b) {
        let tmp = dir.join("boost.json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, path(dir));
        }
    }
}

pub fn load(dir: &Path) -> Option<Boost> {
    let b: Boost = serde_json::from_str(&std::fs::read_to_string(path(dir)).ok()?).ok()?;
    (b.level.is_finite() && b.set.is_finite() && (0.0..=1.0).contains(&b.level) && (0.0..=1.0).contains(&b.set)).then_some(b)
}

pub fn clear(dir: &Path) {
    let _ = std::fs::remove_file(path(dir));
}

/// The mute and level of the speaker.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Vol {
    pub mute: bool,
    pub level: f32,
}

/// A change of boost.json. The caller does every Save BEFORE it writes the device and every Clear AFTER it: a crash in between never loses the record.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Disk {
    Save(Boost),
    Clear,
}

/// The decisions of the audio thread as pure code: no COM, no files. The caller reads the volume, runs a method, writes the disk actions first and the volume after.
pub struct Ctl {
    /// Read from boost.json at start: Mimi died mid-ring, so the old state is still to be put back.
    pending: Option<Boost>,
    /// The state before the boost of the ring that runs now (also on disk).
    saved: Option<Boost>,
    /// A Restore came; it waits for a device if there is none.
    want_restore: bool,
    /// A ring runs (Boost came, Restore not yet): a returning device is boosted again.
    ringing: bool,
    /// The boost of this ring was checked on a device. A new device clears it.
    checked: bool,
}

impl Ctl {
    pub fn new(pending: Option<Boost>) -> Self {
        Ctl { pending, saved: None, want_restore: false, ringing: false, checked: false }
    }

    /// Nothing waits: the caller may skip the volume read.
    pub fn idle(&self) -> bool {
        self.pending.is_none() && !self.want_restore && !(self.ringing && !self.checked)
    }

    /// A Boost command came. It works on the next tick, now or when a device is back.
    pub fn request_boost(&mut self) {
        self.ringing = true;
        self.checked = false;
    }

    /// The speaker was lost and found again: check the boost again if a ring still runs.
    pub fn device_back(&mut self) {
        self.checked = false;
    }

    pub fn request_restore(&mut self) {
        self.want_restore = true;
        self.ringing = false;
    }

    /// Runs before every command and after every device refresh. Does the recovery and the restore that waited for a device.
    pub fn tick(&mut self, v: &mut Vol) -> Vec<Disk> {
        let mut out = vec![];
        for b in [self.pending.take(), if self.want_restore { self.saved.take() } else { None }].into_iter().flatten() {
            put_back(v, &b);
            out.push(Disk::Clear);
        }
        self.want_restore = false;
        // A ring still runs (it began, or the device came back, after the restore): boost again from the real volume.
        if self.ringing && !self.checked {
            self.checked = true;
            let saves = self.boost(v);
            if !saves.is_empty() {
                out.retain(|d| *d != Disk::Clear); // the new record replaces the old one: the file is never deleted and written again
                out.extend(saves);
            }
        }
        out
    }

    /// Unmute and raise a low volume. The old state goes to the disk first. A second Boost in the same ring changes nothing.
    pub fn boost(&mut self, v: &mut Vol) -> Vec<Disk> {
        if self.saved.is_some() || !(v.mute || v.level < 0.5) {
            return vec![];
        }
        let b = Boost { mute: v.mute, level: v.level, set: v.level.max(0.6) };
        self.saved = Some(b);
        v.mute = false;
        v.level = b.set;
        vec![Disk::Save(b)]
    }
}

fn put_back(v: &mut Vol, b: &Boost) {
    if should_restore(b, v.mute, v.level) {
        v.level = b.level;
        v.mute = b.mute;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mimi-boost-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn an_untouched_boost_is_restored_and_a_changed_volume_is_left_alone() {
        let b = Boost { mute: true, level: 0.1, set: 0.6 };
        assert!(should_restore(&b, false, 0.6));
        assert!(should_restore(&b, false, 0.61), "the card rounds the level");
        assert!(!should_restore(&b, false, 0.3), "the owner turned it down after the boost");
        assert!(!should_restore(&b, false, 0.9), "the owner turned it up");
        assert!(!should_restore(&b, true, 0.6), "the owner muted it again");
    }

    #[test]
    fn the_record_is_written_before_the_boost_read_back_and_deleted() {
        let d = tmp("rw");
        assert_eq!(load(&d), None);
        let b = Boost { mute: false, level: 0.25, set: 0.6 };
        save(&d, &b);
        assert_eq!(load(&d), Some(b));
        clear(&d);
        assert_eq!(load(&d), None);
        assert!(!path(&d).exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    fn vol(mute: bool, level: f32) -> Vol {
        Vol { mute, level }
    }

    #[test]
    fn a_boost_that_waited_behind_a_recovery_boosts_again_and_keeps_the_real_old_state() {
        // Mimi died mid-ring: the speaker is at the boosted 0.6, the file holds the old state (muted, 0.1).
        let old = Boost { mute: true, level: 0.1, set: 0.6 };
        let mut c = Ctl::new(Some(old));
        let mut v = vol(false, 0.6);
        // Start order: the recovery first (tick), then the queued Boost of the first re-ring.
        let acts = c.tick(&mut v);
        assert_eq!(v, vol(true, 0.1), "the recovery put the old state back");
        assert_eq!(acts, vec![Disk::Clear]);
        c.request_boost();
        let acts = c.tick(&mut v);
        assert_eq!(v, vol(false, 0.6), "the ring is heard");
        assert_eq!(acts, vec![Disk::Save(old)], "boost.json holds the real old state again");
        // The ring ends: Restore returns to the real old state.
        c.request_restore();
        assert_eq!(c.tick(&mut v), vec![Disk::Clear]);
        assert_eq!(v, vol(true, 0.1));
    }

    #[test]
    fn a_recovery_and_a_boost_in_one_tick_never_delete_the_record() {
        // Start with the boost already queued: the recovery and the boost run in one tick.
        let old = Boost { mute: true, level: 0.1, set: 0.6 };
        let mut c = Ctl::new(Some(old));
        c.request_boost();
        let mut v = vol(false, 0.6);
        let acts = c.tick(&mut v);
        assert_eq!(acts, vec![Disk::Save(old)], "no Clear after the Save: the file keeps the old state");
        assert_eq!(v, vol(false, 0.6));
    }

    #[test]
    fn a_ring_during_a_device_outage_is_boosted_when_the_device_returns() {
        let mut c = Ctl::new(None);
        c.request_boost(); // no device: the caller reads no volume and runs no tick
        assert!(!c.idle(), "the boost still waits");
        c.device_back();
        let mut v = vol(true, 0.2);
        let acts = c.tick(&mut v);
        assert_eq!(acts, vec![Disk::Save(Boost { mute: true, level: 0.2, set: 0.6 })]);
        assert_eq!(v, vol(false, 0.6));
        assert!(c.idle(), "the check is done: no polling while the ring runs");
    }

    #[test]
    fn a_restore_that_waited_runs_before_the_boost_of_a_new_ring() {
        let mut c = Ctl::new(None);
        let mut v = vol(true, 0.2);
        c.boost(&mut v); // ring 1 boosted: saved (true, 0.2), now 0.6
        c.request_restore(); // no device at that time
        c.request_boost(); // ring 2 starts before a device is back
        let acts = c.tick(&mut v);
        assert_eq!(v, vol(false, 0.6), "restored, then boosted again");
        assert_eq!(acts, vec![Disk::Save(Boost { mute: true, level: 0.2, set: 0.6 })]);
    }

    #[test]
    fn a_recovery_never_touches_a_volume_the_owner_changed() {
        let mut c = Ctl::new(Some(Boost { mute: true, level: 0.1, set: 0.6 }));
        let mut v = vol(false, 0.3);
        assert_eq!(c.tick(&mut v), vec![Disk::Clear]);
        assert_eq!(v, vol(false, 0.3));
    }

    #[test]
    fn a_restore_without_a_device_waits_and_keeps_the_record() {
        let mut c = Ctl::new(None);
        let mut v = vol(true, 0.2);
        let acts = c.boost(&mut v);
        assert_eq!(acts.len(), 1);
        c.request_restore();
        // No device: the caller does not run tick. Nothing is lost.
        // The device is back (the volume is still the boosted one):
        assert_eq!(c.tick(&mut v), vec![Disk::Clear]);
        assert_eq!(v, vol(true, 0.2));
        // A second Restore does nothing.
        c.request_restore();
        assert!(c.tick(&mut v).is_empty());
    }

    #[test]
    fn a_loud_volume_is_not_boosted_and_a_second_boost_changes_nothing() {
        let mut c = Ctl::new(None);
        let mut v = vol(false, 0.8);
        assert!(c.boost(&mut v).is_empty());
        let mut q = vol(false, 0.1);
        assert_eq!(c.boost(&mut q).len(), 1);
        assert!(c.boost(&mut q).is_empty());
        assert_eq!(q, vol(false, 0.6));
    }

    #[test]
    fn a_damaged_or_absurd_record_is_ignored() {
        let d = tmp("bad");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(path(&d), "{not json").unwrap();
        assert_eq!(load(&d), None);
        std::fs::write(path(&d), r#"{"mute":false,"level":7.0,"set":0.6}"#).unwrap();
        assert_eq!(load(&d), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
