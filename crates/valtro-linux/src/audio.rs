//! Linux PipeWire (`wpctl`) / PulseAudio (`pactl`) volume & mute control.

pub fn parse_wpctl_volume(out: &str) -> Option<(f32, bool)> {
    let muted = out.contains("[MUTED]");
    let val = out.split("Volume:").nth(1)?.split_whitespace().next()?.parse::<f32>().ok()?;
    Some((val.clamp(0.0, 1.0), muted))
}

#[cfg(target_os = "linux")]
pub fn get_volume() -> Option<(f32, bool)> {
    let out = std::process::Command::new("wpctl").args(["get-volume", "@DEFAULT_AUDIO_SINK@"]).output().ok()?;
    parse_wpctl_volume(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(target_os = "linux")]
pub fn set_volume(level: f32) {
    let v = format!("{:.2}", level.clamp(0.0, 1.0));
    if std::process::Command::new("wpctl").args(["set-volume", "@DEFAULT_AUDIO_SINK@", &v]).status().is_err() {
        let pct = format!("{}%", (level.clamp(0.0, 1.0) * 100.0).round() as u8);
        let _ = std::process::Command::new("pactl").args(["set-sink-volume", "@DEFAULT_SINK@", &pct]).spawn();
    }
}

#[cfg(target_os = "linux")]
pub fn toggle_mute() {
    if std::process::Command::new("wpctl").args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]).status().is_err() {
        let _ = std::process::Command::new("pactl").args(["set-sink-mute", "@DEFAULT_SINK@", "toggle"]).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_volume_and_mute() {
        assert_eq!(parse_wpctl_volume("Volume: 0.65 [MUTED]\n"), Some((0.65, true)));
        assert_eq!(parse_wpctl_volume("Volume: 0.42\n"), Some((0.42, false)));
    }
}
