//! A weather place that cannot be removed is reported, not lost in silence.

use mimi_core::weather;
use std::sync::Arc;

#[test]
fn a_failed_removal_is_reported() {
    let dir = std::env::temp_dir().join(format!("mimi-weather-clear-{}", std::process::id()));
    // A folder where the file belongs: the removal must fail.
    std::fs::create_dir_all(dir.join("weather.json")).unwrap();
    let emit: mimi_core::events::Emit = Arc::new(|_, _| {});
    weather::spawn(&dir, &emit);
    assert!(!weather::weather_clear(&emit));
    std::fs::remove_dir(dir.join("weather.json")).unwrap();
    assert!(weather::weather_clear(&emit), "no file: nothing to remove");
    std::fs::remove_dir_all(dir).unwrap();
}
