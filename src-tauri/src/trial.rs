//! The trial build (cargo feature "trial", never in a release build). It runs beside the installed Mimi's data without
//! touching it: its own identifier (data and WebView2 folders, from the config overlay), its own credential names,
//! no "Start with Windows" entry and no update.

use std::borrow::Cow;

pub const ON: bool = cfg!(feature = "trial");
/// The identifier of mimi-1.2-trial/tauri.trial.conf.json.
pub const ID: &str = "com.mimi.island.try12";

/// Trial code without the trial config would open the owner's real data folders: it must stop.
pub fn wrong_identifier(identifier: &str) -> bool {
    ON && identifier != ID
}

/// The Credential Manager target. The trial has its own names, so it cannot read, replace or delete the real ones.
pub fn target(name: &str) -> Cow<'_, str> {
    if ON { Cow::Owned(format!("try12.{name}")) } else { Cow::Borrowed(name) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trial_keeps_to_its_own_names() {
        assert_eq!(wrong_identifier("com.mimi.island"), ON);
        assert!(!wrong_identifier(ID));
        assert_eq!(target("mimi.google.refresh_token") != "mimi.google.refresh_token", ON);
    }
}
