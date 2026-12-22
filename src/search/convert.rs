//! Exact physical unit conversions, live FX currency lookup, and CSS color parser for Search.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::{Found, Target};
use crate::config::Rgba;

fn fx_cache() -> &'static Mutex<Option<(Instant, HashMap<String, f64>)>> {
    static FX: OnceLock<Mutex<Option<(Instant, HashMap<String, f64>)>>> = OnceLock::new();
    FX.get_or_init(|| Mutex::new(None))
}

static FX_FETCHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Fetches live USD-based FX rates asynchronously (cached 6h, zero blocking).
pub fn warm_fx() {
    let stale = fx_cache()
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|(t, _)| t.elapsed() >= Duration::from_secs(6 * 3600)))
        .unwrap_or(true);
    if !stale || FX_FETCHING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    crate::net::spawn("search-fx-rates", || {
        if let Ok(net) = crate::net::Net::new()
            && let Ok(Some(json)) = net.json("https://open.er-api.com/v6/latest/USD")
            && let Some(obj) = json.get("rates").and_then(|r| r.as_object())
        {
            let map: HashMap<String, f64> = obj
                .iter()
                .filter_map(|(k, v)| v.as_f64().map(|n| (k.to_ascii_uppercase(), n)))
                .collect();
            if !map.is_empty()
                && let Ok(mut g) = fx_cache().lock()
            {
                *g = Some((Instant::now(), map));
            }
        }
        FX_FETCHING.store(false, std::sync::atomic::Ordering::SeqCst);
    });
}

pub fn eval_smart(query: &str) -> Option<Found> {
    if let Some((rgba, hex, summary)) = eval_color(query) {
        return Some(Found {
            name: summary,
            detail: k!("Copy").into(),
            target: Target::Color(rgba, hex),
        });
    }
    if let Some((copy, detail)) = crate::dev::toolbox::search_inline(query) {
        return Some(Found { name: copy.clone(), detail, target: Target::Answer(copy) });
    }
    let (display, copy) = eval_conversion(query)?;
    Some(Found {
        name: format!("= {display}"),
        detail: k!("Copy").into(),
        target: Target::Answer(copy),
    })
}

pub fn eval_color(raw: &str) -> Option<(Rgba, String, String)> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let hex = hex.trim();
        let (r, g, b, a) = match hex.len() {
            3 => {
                let d = |i| u8::from_str_radix(&hex[i..=i], 16).ok().map(|v| v * 17);
                (d(0)?, d(1)?, d(2)?, 255)
            }
            6 => (
                u8::from_str_radix(&hex[0..2], 16).ok()?,
                u8::from_str_radix(&hex[2..4], 16).ok()?,
                u8::from_str_radix(&hex[4..6], 16).ok()?,
                255,
            ),
            8 => (
                u8::from_str_radix(&hex[0..2], 16).ok()?,
                u8::from_str_radix(&hex[2..4], 16).ok()?,
                u8::from_str_radix(&hex[4..6], 16).ok()?,
                u8::from_str_radix(&hex[6..8], 16).ok()?,
            ),
            _ => return None,
        };
        let norm = if a == 255 { format!("#{r:02X}{g:02X}{b:02X}") } else { format!("#{r:02X}{g:02X}{b:02X}{a:02X}") };
        let summary = format!("{norm} · rgb({r}, {g}, {b}) · {}", to_hsl(r, g, b));
        return Some((Rgba(r, g, b, a), norm, summary));
    }
    let inner = s.strip_prefix("rgb(").or_else(|| s.strip_prefix("RGB("))?.strip_suffix(')')?;
    let nums: Vec<u8> = inner.split(',').filter_map(|p| p.trim().parse::<u8>().ok()).collect();
    if nums.len() != 3 {
        return None;
    }
    let (r, g, b) = (nums[0], nums[1], nums[2]);
    let hex = format!("#{r:02X}{g:02X}{b:02X}");
    let summary = format!("{hex} · rgb({r}, {g}, {b}) · {}", to_hsl(r, g, b));
    Some((Rgba(r, g, b, 255), hex, summary))
}

fn to_hsl(r: u8, g: u8, b: u8) -> String {
    let (rf, gf, bf) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 1e-5 {
        return format!("hsl(0, 0%, {}%)", (l * 100.0).round() as i32);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
    let mut h = if (max - rf).abs() < 1e-5 {
        ((gf - bf) / d) % 6.0
    } else if (max - gf).abs() < 1e-5 {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    } * 60.0;
    if h < 0.0 { h += 360.0; }
    format!("hsl({}, {}%, {}%)", h.round() as i32, (s * 100.0).round() as i32, (l * 100.0).round() as i32)
}

pub fn eval_conversion(raw: &str) -> Option<(String, String)> {
    let low = raw.trim().to_ascii_lowercase();
    let (lhs, rhs) = low.split_once(" in ").or_else(|| low.split_once(" to "))?;
    let lhs = lhs.trim();
    let to = rhs.trim();
    if to.is_empty() || to.contains(' ') {
        return None;
    }
    let idx = lhs.find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-' && c != '+')?;
    let val: f64 = lhs[..idx].trim().parse().ok()?;
    let from = lhs[idx..].trim();
    if from.is_empty() {
        return None;
    }
    if let Some(out) = convert_temp(val, from, to).or_else(|| convert_linear(val, from, to)).or_else(|| convert_fx(val, from, to)) {
        let num = fmt_num(out);
        let unit = to.to_ascii_uppercase();
        let copy = if is_fx(to) { num.clone() } else { format!("{num} {to}") };
        return Some((format!("{num} {unit}"), copy));
    }
    None
}

fn convert_temp(v: f64, from: &str, to: &str) -> Option<f64> {
    let c = match from {
        "c" | "°c" | "celsius" => v,
        "f" | "°f" | "fahrenheit" => (v - 32.0) * 5.0 / 9.0,
        "k" | "kelvin" => v - 273.15,
        _ => return None,
    };
    Some(match to {
        "c" | "°c" | "celsius" => c,
        "f" | "°f" | "fahrenheit" => c * 9.0 / 5.0 + 32.0,
        "k" | "kelvin" => c + 273.15,
        _ => return None,
    })
}

fn unit_factor(u: &str) -> Option<(u8, f64)> {
    Some(match u {
        "mm" => (1, 0.001), "cm" => (1, 0.01), "m" => (1, 1.0), "km" => (1, 1000.0),
        "in" | "inch" | "inches" => (1, 0.0254), "ft" | "foot" | "feet" => (1, 0.3048),
        "yd" => (1, 0.9144), "mi" | "mile" | "miles" => (1, 1609.344),
        "mg" => (2, 0.001), "g" => (2, 1.0), "kg" => (2, 1000.0),
        "lb" | "lbs" => (2, 453.59237), "oz" => (2, 28.349523125),
        "b" | "bytes" => (3, 1.0), "kb" => (3, 1024.0), "mb" => (3, 1024.0 * 1024.0),
        "gb" => (3, 1024.0 * 1024.0 * 1024.0), "tb" => (3, 1024.0 * 1024.0 * 1024.0 * 1024.0),
        "ms" => (4, 0.001), "s" | "sec" => (4, 1.0), "min" => (4, 60.0),
        "h" | "hr" | "hrs" => (4, 3600.0), "d" | "day" | "days" => (4, 86400.0),
        "mps" => (5, 1.0), "kmh" | "kph" => (5, 1.0 / 3.6), "mph" => (5, 0.44704),
        _ => return None,
    })
}

fn convert_linear(v: f64, from: &str, to: &str) -> Option<f64> {
    let (kf, ff) = unit_factor(from)?;
    let (kt, ft) = unit_factor(to)?;
    (kf == kt).then_some(v * ff / ft)
}

fn is_fx(u: &str) -> bool {
    u.len() == 3 && u.chars().all(|c| c.is_ascii_alphabetic())
}

fn convert_fx(v: f64, from: &str, to: &str) -> Option<f64> {
    if !is_fx(from) || !is_fx(to) {
        return None;
    }
    let guard = fx_cache().lock().ok()?;
    let (_, map) = guard.as_ref()?;
    let rf = *map.get(&from.to_ascii_uppercase())?;
    let rt = *map.get(&to.to_ascii_uppercase())?;
    (rf > 0.0).then_some(v / rf * rt)
}

fn fmt_num(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let r = (v * 10_000.0).round() / 10_000.0;
    if (r - r.round()).abs() < 1e-6 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r:.4}").trim_end_matches('0').trim_end_matches('.').to_string()
    }
}
