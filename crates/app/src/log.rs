//! Two logs. --log-input: one line per input event, click, window step and UI-thread gap, with ms since the start,
//! one log for the UI thread (`note!`). The run log of every normal run (`keep!`): a few rare lines in the data
//! folder, size-limited, with one old copy. It takes no private text: no titles, names, file names, links or tokens.
//! A write that fails is dropped: a log never disturbs Mimi.

use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

/// The run log turns into the old copy when a line would take it past this.
const LIMIT: u64 = 128 * 1024;

struct RunLog {
    path: PathBuf,
    limit: u64,
    /// The last line without its time: one that repeats is written once.
    last: String,
}

static RUN: Mutex<Option<RunLog>> = Mutex::new(None);

impl RunLog {
    fn write(&mut self, text: &str) {
        if text == self.last {
            return;
        }
        let line = format!("{} {text}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
        if std::fs::metadata(&self.path).is_ok_and(|m| m.len() + line.len() as u64 > self.limit) {
            let _ = std::fs::rename(&self.path, self.path.with_extension("old.log"));
        }
        let file = std::fs::OpenOptions::new().create(true).append(true).open(&self.path);
        if file.and_then(|mut f| f.write_all(line.as_bytes())).is_ok() {
            text.clone_into(&mut self.last);
        }
    }
}

/// Starts the run log as `mimi.log` in this folder.
pub fn keep_in(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    if let Ok(mut run) = RUN.lock() {
        *run = Some(RunLog { path: dir.join("mimi.log"), limit: LIMIT, last: String::new() });
    }
}

/// One line of the run log, from any thread. A line that would have to wait (a panic inside a write) is lost.
pub fn keep_line(text: std::fmt::Arguments) {
    let text = text.to_string();
    if let Ok(mut run) = RUN.try_lock()
        && let Some(run) = run.as_mut()
    {
        run.write(&text);
    }
    line(format_args!("{text}"));
}

/// Where a panic was, and its message only when that is a fixed text of the source: a built message may hold what
/// the owner typed. The path is cut to its last parts: the whole one names the user's folders.
fn panic_line(thread: &str, at: Option<(&str, u32)>, payload: &dyn std::any::Any) -> String {
    let at = at.map_or_else(String::new, |(file, line)| {
        let parts: Vec<&str> = file.rsplit(['/', '\\']).take(3).collect();
        format!("{}:{line}", parts.into_iter().rev().collect::<Vec<_>>().join("/"))
    });
    let what = payload.downcast_ref::<&'static str>().copied().unwrap_or_default();
    format!("panic in {thread} at {at} {what}").trim_end().to_owned()
}

/// Panics of every thread go to the run log too.
pub fn keep_panics() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info.location().map(|l| (l.file(), l.line()));
        keep_line(format_args!("{}", panic_line(std::thread::current().name().unwrap_or("a worker"), at, info.payload())));
        before(info);
    }));
}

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

macro_rules! keep {
    ($($arg:tt)*) => {
        $crate::log::keep_line(format_args!($($arg)*))
    };
}
pub(crate) use keep;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_log_stays_small_and_keeps_one_old_copy() {
        let dir = std::env::temp_dir().join(format!("mimi-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut log = RunLog { path: dir.join("mimi.log"), limit: 200, last: String::new() };
        for n in 0..40 {
            log.write(&format!("line {n}"));
            log.write(&format!("line {n}"));
        }
        let (new, old) = (std::fs::read_to_string(&log.path).unwrap(), std::fs::read_to_string(dir.join("mimi.old.log")).unwrap());
        assert!(new.len() <= 200 && old.len() <= 200);
        assert_eq!(new.matches("line 39").count(), 1, "a line that repeats is written once");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        // A folder where the file should be: the write fails and nothing else happens.
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::create_dir_all(dir.join("mimi.log")).unwrap();
        log.write("lost");
        assert!(log.last != "lost");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_panic_leaves_no_built_text_and_no_user_folder() {
        let built: Box<dyn std::any::Any> = Box::new(String::from("title: Dentist"));
        let fixed: Box<dyn std::any::Any> = Box::new("made-up fault");
        let at = Some((r"C:\Users\Name\.cargo\registry\crate-1.0\src\lib.rs", 7));
        assert_eq!(panic_line("main", at, built.as_ref()), "panic in main at crate-1.0/src/lib.rs:7");
        assert_eq!(panic_line("main", None, fixed.as_ref()), "panic in main at  made-up fault");
    }
}
