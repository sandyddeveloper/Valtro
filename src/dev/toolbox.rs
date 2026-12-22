//! Developer quick utilities: CNG cryptographic UUID v4/v7 generator, Unix timestamp converter,
//! JSON pretty-printer/validator, RFC-4648 Base64 codec, and Search inline detector.

use chrono::{DateTime, Local};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};

pub fn uuid_v4() -> String {
    let mut b = [0u8; 16];
    let _ = unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

pub fn now_unix_secs() -> i64 {
    Local::now().timestamp()
}

pub fn format_timestamp(raw: &str) -> Option<(String, String)> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 14 || !s.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        return None;
    }
    let n: i64 = s.parse().ok()?;
    let secs = if s.len() >= 12 { n / 1000 } else { n };
    if !(946_684_800..=4_102_444_800).contains(&secs) {
        return None;
    }
    let dt_utc = DateTime::from_timestamp(secs, 0)?;
    let dt_loc: DateTime<Local> = dt_utc.into();
    Some((dt_loc.format("%Y-%m-%d %H:%M:%S %:z").to_string(), dt_utc.format("%Y-%m-%d %H:%M:%S UTC").to_string()))
}

pub fn pretty_json(raw: &str) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_str(raw.trim()).map_err(|e| format!("JSON line {}: {}", e.line(), e))?;
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for c in input.chunks(3) {
        let b0 = c[0] as usize;
        let b1 = *c.get(1).unwrap_or(&0) as usize;
        let b2 = *c.get(2).unwrap_or(&0) as usize;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[(n >> 18) & 63] as char);
        out.push(B64[(n >> 12) & 63] as char);
        out.push(if c.len() > 1 { B64[(n >> 6) & 63] as char } else { '=' });
        out.push(if c.len() > 2 { B64[n & 63] as char } else { '=' });
    }
    out
}

pub fn base64_decode_text(raw: &str) -> Option<String> {
    let clean: Vec<u8> = raw.trim().bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.len() < 4 || clean.len() % 4 != 0 {
        return None;
    }
    let val = |b: u8| -> Option<u32> {
        Some(match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        })
    };
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        let p2 = chunk[2] == b'=';
        let p3 = chunk[3] == b'=';
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        let c = if p2 { 0 } else { val(chunk[2])? };
        let d = if p3 { 0 } else { val(chunk[3])? };
        let n = (a << 18) | (b << 12) | (c << 6) | d;
        out.push((n >> 16) as u8);
        if !p2 { out.push(((n >> 8) & 0xFF) as u8); }
        if !p3 { out.push((n & 0xFF) as u8); }
    }
    String::from_utf8(out).ok()
}

pub fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (u16, u8, u8) {
    let (rf, gf, bf) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 1e-5 {
        return (0, 0, (l * 100.0).round() as u8);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let mut h = if (max - rf).abs() < 1e-5 {
        ((gf - bf) / d) + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() < 1e-5 {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    h *= 60.0;
    (h.round() as u16 % 360, (s * 100.0).round() as u8, (l * 100.0).round() as u8)
}

/// Inline smart dev result for Search queries (`uuid`, `now`, unix timestamps, `b64 ...`, JSON).
pub fn search_inline(q: &str) -> Option<(String, String)> {
    let t = q.trim();
    if t.eq_ignore_ascii_case("uuid") {
        let u = uuid_v4();
        return Some((u, "UUID v4 · Copy".into()));
    }
    if t.eq_ignore_ascii_case("epoch") || t.eq_ignore_ascii_case("unix") {
        return Some((now_unix_secs().to_string(), "Unix timestamp (sec) · Copy".into()));
    }
    if let Some((loc, utc)) = format_timestamp(t) {
        return Some((loc, utc));
    }
    if let Some(rest) = t.strip_prefix("b64 ").map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(dec) = base64_decode_text(rest).filter(|s| s.chars().all(|c| !c.is_control())) {
            return Some((dec, "Base64 decoded · Copy".into()));
        }
        return Some((base64_encode(rest.as_bytes()), "Base64 encoded · Copy".into()));
    }
    if (t.starts_with('{') || t.starts_with('['))
        && let Ok(pretty) = pretty_json(t)
    {
        return Some((pretty, "Valid JSON (Copy formatted)".into()));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_base64_json_hsl_and_timestamp_work_accurately() {
        let u = uuid_v4();
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        let b64 = base64_encode(b"Valtro!");
        assert_eq!(base64_decode_text(&b64).as_deref(), Some("Valtro!"));
        assert_eq!(format_timestamp("1700000000").unwrap().1, "2023-11-14 22:13:20 UTC");
        assert!(pretty_json("{\"a\":1}").unwrap().contains("\"a\": 1"));
        assert_eq!(rgb_to_hsl(0x38, 0xBD, 0xF8), (198, 93, 60));
    }
}
