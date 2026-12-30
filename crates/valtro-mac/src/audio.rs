//! macOS system output volume & mute helpers.

/// Clamps normalized `0.0..=1.0` volume into macOS `0..=100` integer percentage.
pub fn to_mac_volume_pct(level: f32) -> u8 {
    (level.clamp(0.0, 1.0) * 100.0).round() as u8
}

#[cfg(target_os = "macos")]
pub fn get_output_volume() -> Option<(f32, bool)> {
    let out = std::process::Command::new("osascript")
        .args(["-e", "set v to get volume settings\nreturn ((output volume of v) as string) & \",\" & ((output muted of v) as string)"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut parts = text.trim().split(',');
    let pct = parts.next()?.parse::<f32>().ok()?;
    let muted = parts.next()?.eq_ignore_ascii_case("true");
    Some(((pct / 100.0).clamp(0.0, 1.0), muted))
}

#[cfg(target_os = "macos")]
pub fn set_output_volume(level: f32) {
    let pct = to_mac_volume_pct(level);
    let script = format!("set volume output volume {pct}");
    let _ = std::process::Command::new("osascript").args(["-e", &script]).spawn();
}

#[cfg(target_os = "macos")]
pub fn set_output_muted(muted: bool) {
    let script = format!("set volume output muted {muted}");
    let _ = std::process::Command::new("osascript").args(["-e", &script]).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_volume_pct_clamps_cleanly() {
        assert_eq!(to_mac_volume_pct(-0.2), 0);
        assert_eq!(to_mac_volume_pct(0.556), 56);
        assert_eq!(to_mac_volume_pct(1.4), 100);
    }
}
