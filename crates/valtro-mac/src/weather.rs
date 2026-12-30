//! macOS Weather (IP geolocation + Open-Meteo via `curl`, zero extra TLS crates).

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MacWeather {
    pub place: String,
    pub temp_c: f32,
    pub condition: String,
}

pub fn wmo_label(code: u32) -> &'static str {
    match code {
        0 => "Clear",
        1..=3 => "Partly Cloudy",
        45 | 48 => "Fog",
        51..=67 => "Rain",
        71..=77 => "Snow",
        80..=82 => "Showers",
        95..=99 => "Thunderstorm",
        _ => "Cloudy",
    }
}

pub fn parse_open_meteo(json: &str, place: &str) -> Option<MacWeather> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let cw = v.get("current_weather")?;
    let temp_c = cw.get("temperature")?.as_f64()? as f32;
    let code = cw.get("weathercode")?.as_u64()? as u32;
    Some(MacWeather {
        place: place.to_string(),
        temp_c,
        condition: wmo_label(code).to_string(),
    })
}

#[cfg(target_os = "macos")]
pub fn fetch_weather() -> Option<MacWeather> {
    let geo_out = std::process::Command::new("curl")
        .args(["-fsSL", "--max-time", "4", "https://get.geojs.io/v1/ip/geo.json"])
        .output()
        .ok()?;
    let geo: serde_json::Value = serde_json::from_slice(&geo_out.stdout).ok()?;
    let lat = geo.get("latitude")?.as_str()?;
    let lon = geo.get("longitude")?.as_str()?;
    let city = geo.get("city").and_then(|c| c.as_str()).unwrap_or("Local");
    let url = format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current_weather=true");
    let wx_out = std::process::Command::new("curl")
        .args(["-fsSL", "--max-time", "4", &url])
        .output()
        .ok()?;
    parse_open_meteo(&String::from_utf8_lossy(&wx_out.stdout), city)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_open_meteo_current_weather() {
        let j = r#"{"current_weather":{"temperature":27.4,"weathercode":2}}"#;
        let w = parse_open_meteo(j, "Chennai").unwrap();
        assert_eq!(w.place, "Chennai");
        assert!((w.temp_c - 27.4).abs() < 0.01);
        assert_eq!(w.condition, "Partly Cloudy");
    }
}
