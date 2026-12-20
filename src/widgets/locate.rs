//! IP-based automatic city and coordinate resolution for the weather widget and auto effects.

use serde_json::Value;

use super::weather::Place;
use crate::net::Net;

const GEOJS_URL: &str = "https://get.geojs.io/v1/ip/geo.json";
const IPWHO_URL: &str = "https://ipwho.is/";

fn coord(v: &Value, key: &str) -> Option<f64> {
    let val = v.get(key)?;
    val.as_f64().or_else(|| val.as_str()?.trim().parse().ok()).filter(|n| n.is_finite())
}

fn pick_name(v: &Value) -> String {
    for key in ["city", "region", "country"] {
        if let Some(s) = v.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            return s.to_string();
        }
    }
    "Current location".to_string()
}

/// Parses `https://get.geojs.io/v1/ip/geo.json` payload into a resolved [`Place`].
pub(super) fn parse_geojs(v: &Value) -> Option<Place> {
    let lat = coord(v, "latitude")?;
    let lon = coord(v, "longitude")?;
    let country = v.get("country_code").and_then(Value::as_str).unwrap_or_default().to_string();
    Some(Place { name: pick_name(v), country, at: (lat, lon) })
}

/// Parses `https://ipwho.is/` payload into a resolved [`Place`].
pub(super) fn parse_ipwho(v: &Value) -> Option<Place> {
    if v.get("success").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    parse_geojs(v)
}

/// Resolves the device's approximate current city and coordinates via HTTPS IP geolocation.
pub(super) fn current_place(net: &Net) -> windows::core::Result<Option<Place>> {
    if let Ok(Some(v)) = net.json(GEOJS_URL)
        && let Some(place) = parse_geojs(&v)
    {
        return Ok(Some(place));
    }
    if let Some(v) = net.json(IPWHO_URL)?
        && let Some(place) = parse_ipwho(&v)
    {
        return Ok(Some(place));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_geojs_and_ipwho_current_location_payloads() {
        let geojs = serde_json::json!({
            "city": "Chennai",
            "country_code": "IN",
            "latitude": "13.0843",
            "longitude": "80.2705"
        });
        assert_eq!(parse_geojs(&geojs), Some(Place { name: "Chennai".into(), country: "IN".into(), at: (13.0843, 80.2705) }));

        let ipwho = serde_json::json!({
            "success": true,
            "city": "Bengaluru",
            "region": "Karnataka",
            "country_code": "IN",
            "latitude": 12.9716,
            "longitude": 77.5946
        });
        assert_eq!(parse_ipwho(&ipwho), Some(Place { name: "Bengaluru".into(), country: "IN".into(), at: (12.9716, 77.5946) }));
        assert_eq!(parse_ipwho(&serde_json::json!({ "success": false, "latitude": 0.0, "longitude": 0.0 })), None);
    }
}