//! What the core needs from the window besides events: opening things. The core makes every allow-list check before the call.
//! Never log the address: a login address carries a one-time state.

use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub enum Open {
    /// A web address, for the default browser.
    Url(String),
    /// A file, with its default program.
    Path(PathBuf),
    /// A file, shown in Explorer.
    Reveal(PathBuf),
}

pub type Opener = Arc<dyn Fn(Open) -> Result<(), String> + Send + Sync>;

/// Test recorder: every request, and always success.
#[cfg(test)]
pub fn recorder() -> (Opener, impl Fn() -> Vec<Open>) {
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let w = log.clone();
    let open: Opener = Arc::new(move |what| {
        w.lock().unwrap().push(what);
        Ok(())
    });
    (open, move || log.lock().unwrap().clone())
}
