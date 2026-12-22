//! Place search (Open-Meteo geocoding) and "Use my location" (Windows Geolocator, best effort).

use super::{clean, get};
use reqwest::Url;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Debug, PartialEq)]
pub struct Found {
    name: String,
    admin: String,
    country: String,
    lat: f64,
    lon: f64,
}

#[derive(Deserialize)]
struct Answer {
    results: Option<Vec<Hit>>,
}
#[derive(Deserialize)]
struct Hit {
    name: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    admin1: Option<String>,
    country: Option<String>,
}

fn parse(body: &[u8]) -> Result<Vec<Found>, String> {
    let a: Answer = serde_json::from_slice(body).map_err(|_| "unreadable answer".to_string())?;
    let round = |v: f64| (v * 100.0).round() / 100.0;
    Ok(a.results
        .unwrap_or_default()
        .into_iter()
        .filter_map(|h| {
            let (name, lat, lon) = (clean(&h.name?), h.latitude?, h.longitude?);
            let ok = !name.is_empty() && lat.is_finite() && lon.is_finite() && (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
            ok.then(|| Found { name, admin: clean(&h.admin1.unwrap_or_default()), country: clean(&h.country.unwrap_or_default()), lat: round(lat), lon: round(lon) })
        })
        .take(5)
        .collect())
}

fn search_url(query: &str, lang: &str) -> Url {
    let mut u = Url::parse("https://geocoding-api.open-meteo.com/v1/search").expect("constant address");
    u.query_pairs_mut().append_pair("name", query).append_pair("count", "5").append_pair("language", lang).append_pair("format", "json");
    u
}

/// Up to 5 places for a typed name. Only the typed name leaves the PC.
#[tauri::command(async)]
pub fn weather_search(query: String) -> Result<Vec<Found>, String> {
    let q = query.trim();
    if q.is_empty() || q.chars().count() > 60 || q.chars().any(char::is_control) {
        return Err("Type a city name (up to 60 letters).".into());
    }
    parse(&get(&search_url(q, crate::lang::code()))?).map_err(|_| "Could not search. Try again later.".to_string())
}

/// Windows location, only if the owner allowed it for desktop apps. Nothing is sent anywhere here.
#[cfg(windows)]
#[tauri::command(async)]
pub fn weather_locate() -> Result<(f64, f64), String> {
    use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};
    use windows::Foundation::TimeSpan;
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
    let off = || "Windows location is off for apps. Type a city instead.".to_string();
    // SAFETY: first WinRT call on this worker thread; "already initialised" is fine.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    // ponytail: best effort. Desktop apps get an answer only when "Let desktop apps access your location" is on.
    let access = Geolocator::RequestAccessAsync().and_then(|a| a.join()).map_err(|_| off())?;
    if access != GeolocationAccessStatus::Allowed {
        return Err(off());
    }
    let ticks = |secs: i64| TimeSpan { duration: secs * 10_000_000 };
    let pos = Geolocator::new()
        .and_then(|g| g.GetGeopositionAsyncWithAgeAndTimeout(ticks(600), ticks(10)))
        .and_then(|a| a.join())
        .and_then(|p| p.Coordinate())
        .and_then(|c| c.Point())
        .and_then(|p| p.Position())
        .map_err(|_| "Could not read your location. Type a city instead.".to_string())?;
    Ok((pos.Latitude, pos.Longitude))
}

#[cfg(not(windows))]
#[tauri::command]
pub fn weather_locate() -> Result<(f64, f64), String> {
    Err("Type a city instead.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_is_cleaned_and_limited() {
        let body = r#"{"results":[{"name":"Tbilisi","latitude":41.69143,"longitude":44.83412,"admin1":"Tbilisi","country":"Georgia"},
            {"name":"Bad","latitude":99,"longitude":1},{"name":"NoLon","latitude":1},{"latitude":1,"longitude":1},
            {"name":"A\u0007B","latitude":-1.5,"longitude":2.005}, {"name":"c","latitude":1,"longitude":1},{"name":"d","latitude":1,"longitude":1},
            {"name":"e","latitude":1,"longitude":1},{"name":"f","latitude":1,"longitude":1}]}"#;
        let r = parse(body.as_bytes()).unwrap();
        assert_eq!(r.len(), 5);
        assert_eq!(r[0], Found { name: "Tbilisi".into(), admin: "Tbilisi".into(), country: "Georgia".into(), lat: 41.69, lon: 44.83 });
        assert_eq!(r[1].name, "AB");
        assert!(parse(br#"{"generationtime_ms":0.2}"#).unwrap().is_empty(), "no match is an empty list");
        assert!(parse(b"nope").is_err());
    }

    #[test]
    fn search_query_is_encoded_and_limited() {
        assert!(search_url("São Paulo & co=1", "en").as_str().contains("name=S%C3%A3o+Paulo+%26+co%3D1"));
        assert!(search_url("Москва", "ru").as_str().contains("language=ru"));
        assert!(search_url("Bakı", "az").as_str().contains("name=Bak%C4%B1&count=5&language=az"));
        assert!(weather_search(String::new()).is_err());
        assert!(weather_search("x".repeat(61)).is_err());
        assert!(weather_search("a\nb".into()).is_err());
    }
}
