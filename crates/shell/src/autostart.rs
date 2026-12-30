//! "Start with Windows": the HKCU Run value "Mimi" = `"<exe>" --autostart`, as tauri-plugin-autostart wrote it,
//! so that a user keeps their choice. Task Manager's "disabled" mark (StartupApproved) is read and written the same way.
//! On by default (owner request): turned on once, at the first start of an installed Mimi (lib.rs autostart_default).

use mimi_core::greeting::AUTOSTART_ARG;
use mimi_core::installdir::{self, RunAction};
use std::path::Path;

mod registry;
pub use registry::{Registry, Root, WinRegistry};

const RUN: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "Mimi";
const APPROVED_ON: [u8; 12] = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
/// The marker of the one-time default; tour.rs reads it too.
const MARK: &str = "autostart-default-done";

pub struct Autostart<R> {
    reg: R,
    exe: String,
    /// Only an installed release exe may touch the entry (installdir.rs): a dev, test or portable copy would move
    /// or delete the installed Mimi's "Start with Windows".
    may_change: bool,
}

impl Autostart<WinRegistry> {
    /// For the running exe.
    pub fn system() -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
        Ok(Self::new(WinRegistry, exe, !cfg!(debug_assertions) && installdir::running_installed()))
    }
}

impl<R: Registry> Autostart<R> {
    pub fn new(reg: R, exe: String, may_change: bool) -> Self {
        Self { reg, exe, may_change }
    }

    /// False for a dev, test or portable copy: the switch is shown as not available.
    pub fn may_change(&self) -> bool {
        self.may_change
    }

    fn command(&self) -> String {
        format!("\"{}\" {AUTOSTART_ARG}", self.exe)
    }

    /// Registered, and not switched off in Task Manager.
    pub fn is_enabled(&self) -> bool {
        let roots = [Root::Machine, Root::User];
        let registered = roots.iter().any(|r| self.reg.string(*r, RUN, NAME).is_some());
        registered && roots.iter().all(|r| self.reg.bytes(*r, APPROVED, NAME).is_none_or(|b| b.len() < 8 || b.iter().rev().take(8).all(|v| *v == 0)))
    }

    fn allowed(&self) -> Result<(), String> {
        self.may_change.then_some(()).ok_or_else(|| "Only an installed Mimi changes Start with Windows.".into())
    }

    fn write_run(&self) -> Result<(), String> {
        self.allowed()?;
        self.reg.set_string(Root::User, RUN, NAME, &self.command())
    }

    /// The Run value plus "enabled" in Task Manager's list (only when that key exists).
    pub fn enable(&self) -> Result<(), String> {
        self.write_run()?;
        self.reg.set_bytes_if_key(Root::User, APPROVED, NAME, &APPROVED_ON)
    }

    pub fn disable(&self) -> Result<(), String> {
        self.allowed()?;
        let _ = self.reg.delete(Root::Machine, RUN, NAME); // needs admin rights; only an elevated old start wrote it
        self.reg.delete(Root::User, RUN, NAME)
    }

    /// The owner's switch (tray or Settings): changes the entry and remembers the choice in `config`.
    pub fn set(&self, config: &Path, on: bool) -> Result<(), String> {
        if on { self.enable() } else { self.disable() }?;
        installdir::intent_set(config, on);
        Ok(())
    }

    /// Run at each start, after `tour::spawn` and `whatsnew::spawn` (they read the marker), before the tray is made.
    /// `config` is %APPDATA%\com.mimi.island, `installed` is `installdir::running_installed()`.
    pub fn at_start(&self, config: &Path, installed: bool) {
        if !self.may_change || !installed {
            return; // a test or portable copy must not move the Run key (installdir.rs)
        }
        let mark = config.join(MARK);
        if !mark.exists() {
            if self.enable().is_ok() {
                let _ = std::fs::create_dir_all(config);
                let _ = std::fs::write(&mark, "");
                installdir::intent_set(config, true);
            }
            return;
        }
        let wanted = installdir::intent_get(config).unwrap_or_else(|| {
            let on = self.is_enabled();
            installdir::intent_set(config, on);
            on
        });
        // Self-repair: an uninstall step of an update can delete the value, and a move changes the path.
        // Only the Run value: a "disabled" mark from Task Manager stays (the app's enable() cleared it).
        let current = self.reg.string(Root::User, RUN, NAME).unwrap_or_default();
        if installdir::run_key_action(wanted, &current, &self.exe) == RunAction::Write {
            let _ = self.write_run();
        }
    }
}

#[cfg(test)]
mod tests;
