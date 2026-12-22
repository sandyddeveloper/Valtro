//! Offline astronomical Panchangam calculator: NOAA sunrise/sunset equations
//! and Meeus Ch. 25/47 lunar elongation for Ekadashi, Pradosham, and
//! Sankatahara Chaturthi. Zero API keys, zero network calls.

#[cfg(test)]
#[path = "panchangam_tests.rs"]
mod tests;

use chrono::Local;

use super::dates::Day;
use crate::config::data_dir;
use crate::taskbar::clock::time_of;

const J2000: f64 = 2451545.0;
const UNIX_EPOCH_JD: f64 = 2440587.5;
const DELTA_T_DAYS: f64 = 69.0 / 86_400.0;
const ZENITH_DEG: f64 = 90.833;

/// Principal periodic terms `(d, m, mp, f, coeff_microdeg)` from Meeus Table 47.A.
const MOON_LON_TERMS: [(i32, i32, i32, i32, i32); 30] = [
    (0, 0, 1, 0, 6_288_774),
    (2, 0, -1, 0, 1_274_027),
    (2, 0, 0, 0, 658_314),
    (0, 0, 2, 0, 213_618),
    (0, 1, 0, 0, -185_116),
    (0, 0, 0, 2, -114_332),
    (2, 0, -2, 0, 58_793),
    (2, -1, -1, 0, 57_066),
    (2, 0, 1, 0, 53_322),
    (2, -1, 0, 0, 45_758),
    (0, 1, -1, 0, -40_923),
    (1, 0, 0, 0, -34_720),
    (0, 1, 1, 0, -30_383),
    (2, 0, 0, -2, 15_327),
    (0, 0, 1, 2, -12_528),
    (0, 0, 1, -2, 10_980),
    (4, 0, -1, 0, 10_675),
    (0, 0, 3, 0, 10_034),
    (4, 0, -2, 0, 8_548),
    (2, 1, -1, 0, -7_888),
    (2, 1, 0, 0, -6_766),
    (1, 0, -1, 0, -5_163),
    (1, 1, 0, 0, 4_987),
    (2, -1, 1, 0, 4_036),
    (2, 0, 2, 0, 3_994),
    (4, 0, 0, 0, 3_861),
    (2, 0, -3, 0, 3_665),
    (0, 1, -2, 0, -2_689),
    (2, 0, -1, 2, -2_602),
    (2, -1, -2, 0, 2_390),
];

/// Vratam observances derived from lunar elongation tithi boundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vratam {
    Ekadashi,
    Pradosham,
    SankataharaChaturthi,
}

impl Vratam {
    /// English key for localization (`tr(v.label())`).
    pub fn label(self) -> &'static str {
        match self {
            Vratam::Ekadashi => k!("Ekadashi"),
            Vratam::Pradosham => k!("Pradosham"),
            Vratam::SankataharaChaturthi => k!("Sankatahara Chaturthi"),
        }
    }
}

fn norm360(deg: f64) -> f64 {
    deg.rem_euclid(360.0)
}

/// Returns `(l0_deg, m_rad, e, app_lon_deg, obliq_deg)` for Julian century `t`.
fn sun_geom(t: f64) -> (f64, f64, f64, f64, f64) {
    let l0 = norm360(280.46646 + t * (36_000.76983 + t * 0.0003032));
    let m = 357.52911 + t * (35_999.05029 - 0.0001537 * t);
    let e = 0.016708634 - t * (0.000042037 + 0.0000001267 * t);
    let mr = m.to_radians();
    let c = mr.sin() * (1.914602 - t * (0.004817 + 0.000014 * t))
        + (2.0 * mr).sin() * (0.019993 - 0.000101 * t)
        + (3.0 * mr).sin() * 0.000289;
    let omega = (125.04 - 1_934.136 * t).to_radians();
    let app_lon = norm360((l0 + c) - 0.00569 - 0.00478 * omega.sin());
    let eps0 = 23.0 + (26.0 + (21.448 - t * (46.815 + t * (0.00059 - t * 0.001813))) / 60.0) / 60.0;
    let obliq = eps0 + 0.00256 * omega.cos();
    (l0, mr, e, app_lon, obliq)
}

fn solar_times_at(jd: f64, lat: f64, lon: f64, offset_min: i32) -> Option<(f64, f64)> {
    let t = (jd - J2000) / 36_525.0;
    let (l0, mr, e, app_lon, obliq) = sun_geom(t);
    let eps = obliq.to_radians();
    let decl = (eps.sin() * app_lon.to_radians().sin()).asin();
    let var_y = (eps / 2.0).tan().powi(2);
    let l0r = l0.to_radians();
    let eqt = 4.0
        * (var_y * (2.0 * l0r).sin()
            - 2.0 * e * mr.sin()
            + 4.0 * e * var_y * mr.sin() * (2.0 * l0r).cos()
            - 0.5 * var_y * var_y * (4.0 * l0r).sin()
            - 1.25 * e * e * (2.0 * mr).sin())
        .to_degrees();
    let lat_r = lat.to_radians();
    let cos_h = ZENITH_DEG.to_radians().cos() / (lat_r.cos() * decl.cos()) - lat_r.tan() * decl.tan();
    if !cos_h.is_finite() || cos_h.abs() > 1.0 {
        return None;
    }
    let ha_deg = cos_h.acos().to_degrees();
    let noon = 720.0 - 4.0 * lon - eqt + f64::from(offset_min);
    Some((noon - 4.0 * ha_deg, noon + 4.0 * ha_deg))
}

/// Computes local `(sunrise_min, sunset_min)` since midnight using NOAA solar equations.
/// Returns `None` during polar day or polar night.
pub fn sunrise_sunset(day: Day, lat: f64, lon: f64, offset_min: i32) -> Option<(u32, u32)> {
    let jd0 = UNIX_EPOCH_JD + day.number() as f64;
    let off_days = f64::from(offset_min) / 1440.0;
    let (sr0, ss0) = solar_times_at(jd0 + 0.5 - off_days, lat, lon, offset_min)?;
    let (sr, _) = solar_times_at(jd0 + sr0 / 1440.0 - off_days, lat, lon, offset_min)?;
    let (_, ss) = solar_times_at(jd0 + ss0 / 1440.0 - off_days, lat, lon, offset_min)?;
    let clamp = |m: f64| m.round().rem_euclid(1440.0) as u32;
    Some((clamp(sr), clamp(ss)))
}

/// Formats minutes since midnight using the user's configured 12h / 24h / system clock format.
pub fn format_time_min(min: u32) -> String {
    time_of((min % 1440) as u16)
}

/// Returns formatted `(sunrise, sunset)` strings honoring the active clock format.
pub fn sunrise_sunset_text(day: Day, lat: f64, lon: f64, offset_min: i32) -> Option<(String, String)> {
    let (sr, ss) = sunrise_sunset(day, lat, lon, offset_min)?;
    Some((format_time_min(sr), format_time_min(ss)))
}

/// Returns the PC's current local UTC offset in minutes.
pub fn local_offset_minutes() -> i32 {
    Local::now().offset().local_minus_utc() / 60
}

fn read_cached_coords() -> Option<(f64, f64)> {
    let bytes = std::fs::read(data_dir().join("weather.json")).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let num = |keys: &[&str]| {
        keys.iter().find_map(|k| {
            let val = v.get(*k)?;
            val.as_f64().or_else(|| val.as_str()?.trim().parse().ok()).filter(|n| n.is_finite())
        })
    };
    let lat = num(&["latitude", "lat"])?;
    let lon = num(&["longitude", "lon", "lng"])?;
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some((lat, lon))
}

fn default_lat_for_offset(offset_min: i32) -> f64 {
    match offset_min {
        330 => 13.08,
        0 | 60 => 51.51,
        -600..=-240 => 39.83,
        120..=180 => 48.86,
        480 => 22.32,
        540 => 35.68,
        600 => -33.87,
        _ => 20.0,
    }
}

/// Resolves `(lat, lon, utc_offset_min)` offline from cached `data/weather.json`
/// if present, otherwise derived from the PC's local UTC offset.
pub fn resolve_coords() -> (f64, f64, i32) {
    let offset_min = local_offset_minutes();
    if let Some((lat, lon)) = read_cached_coords() {
        return (lat, lon, offset_min);
    }
    let lon = (f64::from(offset_min) / 60.0) * 15.0;
    (default_lat_for_offset(offset_min), lon.clamp(-180.0, 180.0), offset_min)
}

/// Lunar elongation `(lambda_moon - lambda_sun) mod 360` at UTC Julian Day `jd_utc`.
/// Uses Meeus Ch. 25 (Sun) and simplified principal terms from Ch. 47 (Moon).
pub fn lunar_elongation(jd_utc: f64) -> f64 {
    let t = (jd_utc + DELTA_T_DAYS - J2000) / 36_525.0;
    let (t2, t3, t4) = (t * t, t * t * t, t * t * t * t);
    let lp = 218.3164477 + 481_267.88123421 * t - 0.0015786 * t2 + t3 / 538_841.0 - t4 / 65_194_000.0;
    let d = 297.8501921 + 445_267.1114034 * t - 0.0018819 * t2 + t3 / 545_868.0 - t4 / 113_065_000.0;
    let m = 357.5291092 + 35_999.0502909 * t - 0.0001536 * t2 + t3 / 24_490_000.0;
    let mp = 134.9633964 + 477_198.8675055 * t + 0.0087414 * t2 + t3 / 69_699.0 - t4 / 14_712_000.0;
    let f = 93.2720950 + 483_202.0175233 * t - 0.0036539 * t2 - t3 / 3_526_000.0 + t4 / 863_310_000.0;
    let e = 1.0 - 0.002516 * t - 0.0000074 * t2;

    let mut sl = 3_958.0 * (119.75 + 131.849 * t).to_radians().sin()
        + 1_962.0 * (lp - f).to_radians().sin()
        + 318.0 * (53.09 + 479_264.290 * t).to_radians().sin();
    for (cd, cm, cmp, cf, coeff) in MOON_LON_TERMS {
        let arg = (f64::from(cd) * d + f64::from(cm) * m + f64::from(cmp) * mp + f64::from(cf) * f).to_radians();
        let factor = match cm.abs() {
            1 => e,
            2 => e * e,
            _ => 1.0,
        };
        sl += f64::from(coeff) * factor * arg.sin();
    }
    let moon_lon = norm360(lp + sl / 1_000_000.0);
    let sun_lon = sun_geom(t).3;
    norm360(moon_lon - sun_lon)
}

fn elongation_at_min(day: Day, local_min: u32, offset_min: i32) -> f64 {
    let jd = UNIX_EPOCH_JD + day.number() as f64 + (f64::from(local_min) - f64::from(offset_min)) / 1440.0;
    lunar_elongation(jd)
}

/// True if target tithi `[lo, hi)` is first observed on `cur` (handles both
/// double-sunrise tithis and short skipped-sunrise tithis without duplicates).
fn tithi_hits(e_prev: f64, e_cur: f64, e_next: f64, lo: f64, hi: f64) -> bool {
    let in_cur = e_cur >= lo && e_cur < hi;
    let in_prev = e_prev >= lo && e_prev < hi;
    if in_cur && !in_prev {
        return true;
    }
    let step = norm360(e_next - e_cur);
    !in_cur && norm360(lo - e_cur) < step && norm360(hi - e_cur) <= step
}

/// Detects Ekadashi (at sunrise), Pradosham (at sunset), and Sankatahara
/// Chaturthi (at dusk/sunset) for `day` at `(lat, lon, offset_min)`.
pub fn vratams_on_at(day: Day, lat: f64, lon: f64, offset_min: i32) -> Vec<Vratam> {
    let prev = Day::from_number(day.number() - 1);
    let next = Day::from_number(day.number() + 1);
    let ref_times = |d: Day| sunrise_sunset(d, lat, lon, offset_min).unwrap_or((360, 1080));
    let (sr_p, ss_p) = ref_times(prev);
    let (sr_c, ss_c) = ref_times(day);
    let (sr_n, ss_n) = ref_times(next);

    let mut out = Vec::new();
    let (ep, ec, en) = (
        elongation_at_min(prev, sr_p, offset_min),
        elongation_at_min(day, sr_c, offset_min),
        elongation_at_min(next, sr_n, offset_min),
    );
    if tithi_hits(ep, ec, en, 120.0, 132.0) || tithi_hits(ep, ec, en, 300.0, 312.0) {
        out.push(Vratam::Ekadashi);
    }

    let (ep, ec, en) = (
        elongation_at_min(prev, ss_p, offset_min),
        elongation_at_min(day, ss_c, offset_min),
        elongation_at_min(next, ss_n, offset_min),
    );
    if tithi_hits(ep, ec, en, 144.0, 156.0) || tithi_hits(ep, ec, en, 324.0, 336.0) {
        out.push(Vratam::Pradosham);
    }
    if tithi_hits(ep, ec, en, 216.0, 228.0) {
        out.push(Vratam::SankataharaChaturthi);
    }
    out
}

/// Detects vratams for `day` using [`resolve_coords`].
pub fn vratams_on(day: Day) -> Vec<Vratam> {
    let (lat, lon, off) = resolve_coords();
    vratams_on_at(day, lat, lon, off)
}
