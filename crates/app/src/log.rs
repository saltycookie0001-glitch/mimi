//! --log-input: one line per input event, click, window step and UI-thread gap, with ms since the start.
//! One log for the UI thread.

use std::cell::RefCell;
use std::io::Write;
use std::time::Instant;

thread_local!(static LOG: RefCell<Option<(std::fs::File, Instant)>> = const { RefCell::new(None) });

pub fn open(path: &std::path::Path) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    writeln!(file, "start unix_ms={unix} pid={}", std::process::id())?;
    LOG.set(Some((file, Instant::now())));
    Ok(())
}

pub fn on() -> bool {
    LOG.with_borrow(Option::is_some)
}

pub fn line(text: std::fmt::Arguments) {
    LOG.with_borrow_mut(|log| {
        if let Some((file, start)) = log {
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            // A full disk must not stop Mimi: the line is lost.
            let _ = writeln!(file, "{ms:10.1} {text}");
        }
    });
}

macro_rules! note {
    ($($arg:tt)*) => {
        $crate::log::line(format_args!($($arg)*))
    };
}
pub(crate) use note;
