//! ponytail: TEMPORARY diagnostics for the report "Mimi disappears on click" (2026-12-19). Remove this file, its
//! calls in lib.rs and system.rs, and src/trace.ts once the cause is found and confirmed.
//!
//! Keeps the last 200 state transitions (tuck, close, mode, hover, click-through, press, full-screen hide) in
//! `%LOCALAPPDATA%\com.mimi.island\debug-transitions.log`, at most 64 KB, oldest lines dropped first.
//! A line holds modes, flags and pointer coordinates only: no titles, file names or text.
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};

const MAX_LINES: usize = 200;
const MAX_LINE: usize = 240;
const MAX_BYTES: usize = 64 * 1024;

struct Log {
    path: Option<PathBuf>,
    lines: VecDeque<String>,
}

static LOG: Mutex<Log> = Mutex::new(Log { path: None, lines: VecDeque::new() });

/// Date and time of a Unix time in milliseconds, as `2026-12-19T06:50:12.345Z` (UTC).
fn iso(ms: u128) -> String {
    let (secs, milli) = ((ms / 1000) as i64, (ms % 1000) as u32);
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days since 1970-01-01 to a calendar date (Howard Hinnant's civil_from_days).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{milli:03}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// One clean line: no control characters, at most `MAX_LINE` characters.
fn clean(line: &str) -> String {
    line.chars().filter(|c| !c.is_control()).take(MAX_LINE).collect()
}

/// Adds a line and drops the oldest ones past 200 lines or 64 KB.
fn push(lines: &mut VecDeque<String>, line: String) {
    lines.push_back(line);
    while lines.len() > MAX_LINES {
        lines.pop_front();
    }
    while lines.len() > 1 && lines.iter().map(|l| l.len() + 1).sum::<usize>() > MAX_BYTES {
        lines.pop_front();
    }
}

/// Loads the old lines, so the history survives a restart.
pub fn init(app: &AppHandle) {
    let Ok(dir) = app.path().app_local_data_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    // Test hook: a test exe must not write into the owner's log.
    let path = hook!("MIMI_TEST_TRACE_FILE").map_or_else(|| dir.join("debug-transitions.log"), PathBuf::from);
    let mut log = LOG.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(text) = std::fs::read_to_string(&path) {
        for l in text.lines() {
            push(&mut log.lines, clean(l));
        }
    }
    log.path = Some(path);
    drop(log);
    log_line("rust start");
}

pub fn log_line(line: &str) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let mut log = LOG.lock().unwrap_or_else(|e| e.into_inner());
    push(&mut log.lines, format!("{} {}", iso(now), clean(line)));
    if let Some(p) = &log.path {
        let text = log.lines.iter().fold(String::new(), |mut s, l| {
            s.push_str(l);
            s.push('\n');
            s
        });
        let _ = std::fs::write(p, text);
    }
}

/// The page reports its own transitions (see src/trace.ts).
#[tauri::command]
pub async fn dbg_transition(line: String) { // async: the file write must not run on the UI thread
    log_line(&format!("js {line}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_time_becomes_utc_text() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(1_766_127_012_345), "2025-12-19T06:50:12.345Z");
        assert_eq!(iso(951_782_400_000), "2000-02-29T00:00:00.000Z", "leap day");
    }

    #[test]
    fn ring_keeps_the_last_200_lines_and_64_kb() {
        let mut lines = VecDeque::new();
        for i in 0..500 {
            push(&mut lines, format!("line {i}"));
        }
        assert_eq!(lines.len(), MAX_LINES);
        assert_eq!(lines.front().map(String::as_str), Some("line 300"));
        let mut big = VecDeque::new();
        for _ in 0..100 {
            push(&mut big, "x".repeat(1000));
        }
        assert!(big.iter().map(|l| l.len() + 1).sum::<usize>() <= MAX_BYTES);
    }

    #[test]
    fn a_line_has_no_control_characters_and_a_limit() {
        assert_eq!(clean("a\r\nb\tc"), "abc");
        assert_eq!(clean(&"y".repeat(1000)).len(), MAX_LINE);
    }
}
