//! Weather glance (Open-Meteo: free, no key). Only the chosen place (latitude and longitude rounded to
//! 2 decimals, about 1 km) goes out, to two fixed hosts. Every answer is parsed into typed structs and
//! range-checked here, so the page only ever sees clean numbers.
//! Data by Open-Meteo.com (CC BY 4.0; free for non-commercial use under 10,000 calls a day; Mimi makes about 48).

pub mod geo;

use crate::events::{Emit, send};
use chrono::{Duration as Span, NaiveDateTime};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const HOSTS: [&str; 2] = ["api.open-meteo.com", "geocoding-api.open-meteo.com"];
const REFRESH: Duration = Duration::from_secs(30 * 60);
const RETRY: Duration = Duration::from_secs(3 * 60);
/// How long an old reading stays on the chip when the network is down.
const STALE: Duration = Duration::from_secs(3 * 3600);
const BODY_MAX: u64 = 256 * 1024;

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Place {
    lat: f64,
    lon: f64,
    name: String,
    /// "c" or "f"
    unit: String,
}

/// What the chip shows. Sent to the page as the "weather" event (null = no place or no data).
#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Wx {
    temp: i32,
    feels: i32,
    /// WMO weather code
    code: u8,
    is_day: bool,
    /// Minutes until rain, when rain starts within 2 hours (None while it already rains).
    rain_in_min: Option<u32>,
    unit: String,
    name: String,
}

static PATH: OnceLock<PathBuf> = OnceLock::new();
static NUDGE: OnceLock<Sender<()>> = OnceLock::new();
static LAST: Mutex<Option<(Wx, Instant)>> = Mutex::new(None);

fn place_ok(p: &Place) -> bool {
    p.lat.is_finite() && p.lon.is_finite() && (-90.0..=90.0).contains(&p.lat) && (-180.0..=180.0).contains(&p.lon) && !p.name.is_empty() && (p.unit == "c" || p.unit == "f")
}

/// A damaged file is the only copy of the old place: it is copied to weather.json.bak before the new one takes its name.
/// A file that cannot be read, or cannot be copied, is not written over.
fn save_place(path: &std::path::Path, p: &Place) -> Result<(), String> {
    let damaged = match std::fs::read_to_string(path) {
        Ok(t) => !serde_json::from_str::<Place>(&t).is_ok_and(|old| place_ok(&old)),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.to_string()),
    };
    if damaged {
        std::fs::copy(path, path.with_extension("json.bak")).map_err(|e| e.to_string())?;
    }
    crate::datafile::replace(path, &serde_json::to_string(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn load() -> Option<Place> {
    let t = std::fs::read_to_string(PATH.get()?).ok()?;
    serde_json::from_str::<Place>(&t).ok().filter(place_ok)
}

/// Text from the network or the page: no control characters, at most 60 characters.
pub(crate) fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_string()
}

fn nudge() {
    if let Some(n) = NUDGE.get() {
        let _ = n.send(());
    }
}

// ---------- network ----------

/// One GET to an allowed Open-Meteo host: https only, no redirects, small answer, no personal headers.
pub(crate) fn get(url: &Url) -> Result<Vec<u8>, String> {
    static HTTP: OnceLock<Option<reqwest::blocking::Client>> = OnceLock::new();
    if url.scheme() != "https" || !url.host_str().is_some_and(|h| HOSTS.contains(&h)) {
        return Err("host not allowed".into());
    }
    let http = HTTP
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(15))
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .user_agent(concat!("Mimi/", env!("CARGO_PKG_VERSION")))
                .build()
                .ok() // never fall back to a default client: it would have no https-only and no redirect rule
        })
        .as_ref()
        .ok_or("could not start the connection")?;
    let resp = http.get(url.clone()).send().and_then(|r| r.error_for_status()).map_err(|e| e.without_url().to_string())?;
    let mut body = Vec::new();
    resp.take(BODY_MAX + 1).read_to_end(&mut body).map_err(|e| e.to_string())?;
    if body.len() as u64 > BODY_MAX {
        return Err("answer too large".into());
    }
    Ok(body)
}

fn forecast_url(p: &Place) -> Url {
    let mut u = Url::parse("https://api.open-meteo.com/v1/forecast").expect("constant address");
    u.query_pairs_mut()
        .append_pair("latitude", &format!("{:.2}", p.lat))
        .append_pair("longitude", &format!("{:.2}", p.lon))
        .append_pair("current", "temperature_2m,apparent_temperature,weather_code,is_day")
        .append_pair("hourly", "precipitation_probability,precipitation")
        .append_pair("forecast_hours", "4")
        .append_pair("timezone", "auto")
        .append_pair("temperature_unit", if p.unit == "f" { "fahrenheit" } else { "celsius" });
    u
}

// ---------- parsing ----------

#[derive(Deserialize)]
struct Forecast {
    current: Option<Current>,
    hourly: Option<Hourly>,
}
#[derive(Deserialize)]
struct Current {
    time: String,
    temperature_2m: Option<f64>,
    apparent_temperature: Option<f64>,
    weather_code: Option<u32>,
    is_day: Option<u8>,
}
#[derive(Deserialize, Default)]
struct Hourly {
    #[serde(default)]
    time: Vec<String>,
    #[serde(default)]
    precipitation_probability: Vec<Option<f64>>,
    #[serde(default)]
    precipitation: Vec<Option<f64>>,
}

fn stamp(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").ok()
}

/// Rain codes: drizzle, rain, freezing rain, showers, thunderstorm.
fn raining(code: u8) -> bool {
    matches!(code, 51..=67 | 80..=82 | 95..=99)
}

/// Minutes until the first hour with rain (chance of 60 percent or more, or 0.3 mm or more) that
/// has not ended yet and starts within 2 hours. Times are the place's own clock, like "now".
/// Open-Meteo hourly values cover the hour BEFORE their timestamp: the row for 18:00 is 17:00 to 18:00.
fn rain_soon(h: &Hourly, now: NaiveDateTime) -> Option<u32> {
    for (i, t) in h.time.iter().enumerate() {
        let Some(end) = stamp(t) else { continue };
        let prob = h.precipitation_probability.get(i).copied().flatten().unwrap_or(0.0); // some regions send only the amount
        let mm = h.precipitation.get(i).copied().flatten().unwrap_or(0.0);
        let start = end - Span::hours(1);
        if (prob >= 60.0 || mm >= 0.3) && end > now && start <= now + Span::hours(2) {
            return Some((start - now).num_minutes().max(0) as u32);
        }
    }
    None
}

fn parse_forecast(body: &[u8], p: &Place) -> Result<Wx, String> {
    let f: Forecast = serde_json::from_slice(body).map_err(|_| "unreadable answer".to_string())?;
    let c = f.current.ok_or("no current weather")?;
    let (Some(t), Some(feels), Some(code)) = (c.temperature_2m, c.apparent_temperature, c.weather_code) else {
        return Err("incomplete answer".into());
    };
    // -150..160 covers Celsius and Fahrenheit; anything else is a broken answer.
    if ![t, feels].iter().all(|v| v.is_finite() && (-150.0..=160.0).contains(v)) || code > 99 {
        return Err("values out of range".into());
    }
    let code = code as u8;
    let rain = if raining(code) { None } else { stamp(&c.time).zip(f.hourly).and_then(|(now, h)| rain_soon(&h, now)) };
    Ok(Wx { temp: t.round() as i32, feels: feels.round() as i32, code, is_day: c.is_day != Some(0), rain_in_min: rain, unit: p.unit.clone(), name: p.name.clone() })
}

// ---------- thread and commands ----------

fn publish(emit: &Emit, w: Option<Wx>) {
    send(emit, "weather", &w);
}

pub fn spawn(dir: &Path, emit: &Emit) {
    {
        let _ = PATH.set(dir.join("weather.json"));
    }
    let (tx, rx) = mpsc::channel();
    let _ = NUDGE.set(tx);
    let emit = emit.clone();
    std::thread::spawn(move || {
        let _ = rx.recv_timeout(Duration::from_secs(4)); // let the page start first
        // Test hook: MIMI_TEST_WEATHER=rain|snow|thunder shows that weather (no network, no place needed).
        if let Some(code) = hook!("MIMI_TEST_WEATHER").and_then(|v| match v.as_str() {
            "rain" => Some(63),
            "snow" => Some(73),
            "thunder" => Some(95),
            _ => None,
        }) {
            let w = Wx { temp: 4, feels: 1, code, is_day: true, rain_in_min: None, unit: "c".into(), name: "Test".into() };
            *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((w.clone(), Instant::now()));
            publish(&emit, Some(w));
            loop {
                std::thread::sleep(Duration::from_secs(3600));
            }
        }
        loop {
            let wait = match load() {
                None => {
                    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    publish(&emit, None);
                    REFRESH
                }
                Some(p) => match get(&forecast_url(&p)).and_then(|b| parse_forecast(&b, &p)) {
                    Ok(w) => {
                        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((w.clone(), Instant::now()));
                        publish(&emit, Some(w));
                        REFRESH
                    }
                    Err(_) => {
                        // Keep the old reading for a while (network down); then hide the chip.
                        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
                        if last.as_ref().is_some_and(|(_, at)| at.elapsed() > STALE) {
                            *last = None;
                            publish(&emit, None);
                        }
                        RETRY
                    }
                },
            };
            if rx.recv_timeout(wait).is_ok() {
                while rx.try_recv().is_ok() {}
            }
        }
    });
}
pub fn weather_now() -> Option<Wx> {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(w, _)| w.clone())
}

/// The saved place (name and unit), for the Settings row.
pub fn weather_place() -> Option<(String, String)> {
    load().map(|p| (p.name, p.unit))
}
pub fn weather_set(emit: &Emit, lat: f64, lon: f64, name: String, unit: String) -> Result<(), String> {
    let round = |v: f64| (v * 100.0).round() / 100.0;
    let p = Place { lat: round(lat), lon: round(lon), name: clean(&name), unit };
    if !place_ok(&p) {
        return Err("That place is not valid.".into());
    }
    let path = PATH.get().ok_or("no config folder")?;
    save_place(path, &p)?;
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    publish(emit, None); // the old city must not stay on the chip while the new one loads
    nudge();
    Ok(())
}
/// False: the place could not be removed, so it comes back at the next start.
pub fn weather_clear(emit: &Emit) -> bool {
    let cleared = PATH.get().is_none_or(|p| std::fs::remove_file(p).map_or_else(|e| e.kind() == std::io::ErrorKind::NotFound, |()| true));
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    publish(emit, None);
    nudge();
    cleared
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_place_is_copied_aside_before_the_new_one() {
        let dir = std::env::temp_dir().join(format!("mimi-weather-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("weather.json");
        std::fs::write(&p, "{broken").unwrap();
        let place = Place { lat: 1.0, lon: 2.0, name: "Test".into(), unit: "c".into() };
        save_place(&p, &place).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("weather.json.bak")).unwrap(), "{broken");
        assert!(std::fs::read_to_string(&p).unwrap().contains("Test"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn emits_weather_and_null() {
        let (emit, seen) = crate::events::recorder();
        publish(&emit, Some(Wx { temp: 4, feels: 1, code: 63, is_day: true, rain_in_min: None, unit: "c".into(), name: "Test".into() }));
        weather_clear(&emit); // no config folder set: nothing on disk, no network
        assert_eq!(seen(), [r#"weather {"temp":4,"feels":1,"code":63,"is_day":true,"rain_in_min":null,"unit":"c","name":"Test"}"#, "weather null"]);
    }

    const SAMPLE: &str = r#"{"latitude":41.73,"longitude":44.81,"utc_offset_seconds":14400,"current":{"time":"2026-12-16T22:30","interval":900,"temperature_2m":5.2,"apparent_temperature":-1.1,"weather_code":3,"is_day":0},"hourly":{"time":["2026-12-16T22:00","2026-12-16T23:00","2026-12-17T00:00","2026-12-17T01:00"],"precipitation_probability":[15,10,0,0],"precipitation":[0.00,0.00,0.00,0.00]}}"#;
    fn place() -> Place {
        Place { lat: 41.73, lon: 44.81, name: "Tbilisi".into(), unit: "c".into() }
    }
    fn at(s: &str) -> NaiveDateTime {
        stamp(s).unwrap()
    }
    fn hourly(rows: &[(&str, f64, f64)]) -> Hourly {
        Hourly { time: rows.iter().map(|r| r.0.to_string()).collect(), precipitation_probability: rows.iter().map(|r| Some(r.1)).collect(), precipitation: rows.iter().map(|r| Some(r.2)).collect() }
    }

    #[test]
    fn sample_answer_is_parsed() {
        let w = parse_forecast(SAMPLE.as_bytes(), &place()).unwrap();
        assert_eq!((w.temp, w.feels, w.code, w.is_day, w.rain_in_min), (5, -1, 3, false, None));
        assert_eq!(w.name, "Tbilisi");
    }

    #[test]
    fn broken_answers_are_refused() {
        let p = place();
        for bad in [
            "",
            "{}",
            "[]",
            r#"{"current":{"time":"x"}}"#,
            r#"{"current":{"time":"2026-12-16T22:30","temperature_2m":999,"apparent_temperature":1,"weather_code":3}}"#,
            r#"{"current":{"time":"2026-12-16T22:30","temperature_2m":1,"apparent_temperature":1,"weather_code":500}}"#,
            r#"{"current":{"time":"2026-12-16T22:30","temperature_2m":"warm","apparent_temperature":1,"weather_code":1}}"#,
        ] {
            assert!(parse_forecast(bad.as_bytes(), &p).is_err(), "{bad}");
        }
        // Missing hourly data is fine: just no rain notice.
        let ok = r#"{"current":{"time":"2026-12-16T22:30","temperature_2m":1.4,"apparent_temperature":0.5,"weather_code":0,"is_day":1}}"#;
        let w = parse_forecast(ok.as_bytes(), &p).unwrap();
        assert!(w.is_day && w.rain_in_min.is_none());
    }

    #[test]
    fn rain_soon_cases() {
        // Each row covers the hour BEFORE its time: the 18:00 row is 17:00 to 18:00.
        let h = hourly(&[("2026-12-16T17:00", 10.0, 0.0), ("2026-12-16T18:00", 70.0, 0.1), ("2026-12-16T19:00", 80.0, 1.0), ("2026-12-16T20:00", 0.0, 0.0)]);
        assert_eq!(rain_soon(&h, at("2026-12-16T16:20")), Some(40)); // rain from 17:00
        assert_eq!(rain_soon(&h, at("2026-12-16T17:30")), Some(0)); // this hour is wet already
        assert_eq!(rain_soon(&h, at("2026-12-16T14:30")), None); // 17:00 is more than 2 hours away
        assert_eq!(rain_soon(&h, at("2026-12-16T19:10")), None); // the wet hours are over
        assert_eq!(rain_soon(&h, at("2026-12-16T18:10")), Some(0)); // the 19:00 row (18:00 to 19:00) is wet
        let mm = hourly(&[("2026-12-16T17:00", 20.0, 0.3)]);
        assert_eq!(rain_soon(&mm, at("2026-12-16T15:40")), Some(20)); // amount alone is enough
        assert_eq!(rain_soon(&hourly(&[("2026-12-16T17:00", 59.0, 0.29)]), at("2026-12-16T15:40")), None);
        let only_mm = Hourly { time: vec!["2026-12-16T17:00".into()], precipitation_probability: vec![None], precipitation: vec![Some(1.2)] };
        assert_eq!(rain_soon(&only_mm, at("2026-12-16T15:40")), Some(20), "a missing chance still counts the amount");
        assert_eq!(rain_soon(&Hourly::default(), at("2026-12-16T16:30")), None);
        let odd = Hourly { time: vec!["bad".into(), "2026-12-16T17:00".into()], precipitation_probability: vec![Some(90.0)], precipitation: vec![] };
        assert_eq!(rain_soon(&odd, at("2026-12-16T16:30")), None, "short or odd arrays do not panic");
    }

    #[test]
    fn already_raining_gives_no_rain_soon() {
        let s = SAMPLE.replace("\"weather_code\":3", "\"weather_code\":61").replace("[15,10,0,0]", "[90,90,0,0]");
        assert_eq!(parse_forecast(s.as_bytes(), &place()).unwrap().rain_in_min, None);
        let s = SAMPLE.replace("[15,10,0,0]", "[15,10,90,0]"); // the 00:00 row is 23:00 to 00:00; now is 22:30
        assert_eq!(parse_forecast(s.as_bytes(), &place()).unwrap().rain_in_min, Some(30));
    }

    #[test]
    fn place_rules_and_rounding() {
        assert!(place_ok(&place()));
        for (lat, lon) in [(91.0, 0.0), (0.0, 181.0), (f64::NAN, 0.0), (0.0, f64::INFINITY)] {
            assert!(!place_ok(&Place { lat, lon, ..place() }));
        }
        assert!(!place_ok(&Place { unit: "k".into(), ..place() }));
        assert!(!place_ok(&Place { name: String::new(), ..place() }));
        assert_eq!(clean("  Tbi\u{7}lisi\n"), "Tbilisi");
        assert_eq!(clean(&"x".repeat(100)).len(), 60);
    }

    #[test]
    fn url_has_only_numbers_and_fixed_host() {
        let u = forecast_url(&Place { lat: 41.7312, lon: -0.5, ..place() });
        assert_eq!(u.host_str(), Some("api.open-meteo.com"));
        assert!(u.as_str().contains("latitude=41.73&longitude=-0.50"), "{u}");
        assert!(get(&Url::parse("https://evil.example/v1").unwrap()).is_err());
        assert!(get(&Url::parse("http://api.open-meteo.com/v1").unwrap()).is_err());
        assert!(get(&Url::parse("https://api.open-meteo.com.evil.example/v1").unwrap()).is_err());
    }
}
