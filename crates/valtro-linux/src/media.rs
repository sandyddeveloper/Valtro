//! Linux MPRIS media session controller (`playerctl` + Spotify search URI).

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinuxTrack {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub shuffling: bool,
    pub repeat: String,
}

pub fn parse_playerctl(line: &str) -> Option<LinuxTrack> {
    let mut parts = line.trim().split('\t');
    let app = parts.next()?.to_string();
    let status = parts.next()?;
    let title = parts.next().unwrap_or("").to_string();
    let artist = parts.next().unwrap_or("").to_string();
    let shuffling = parts.next().unwrap_or("Off").eq_ignore_ascii_case("On");
    let repeat = parts.next().unwrap_or("None").to_string();
    if title.is_empty() && artist.is_empty() {
        return None;
    }
    Some(LinuxTrack {
        app,
        title,
        artist,
        playing: status.eq_ignore_ascii_case("Playing"),
        shuffling,
        repeat,
    })
}

pub fn spotify_search_uri(query: &str) -> String {
    let q = query.trim();
    if q.is_empty() {
        return "spotify:".to_string();
    }
    let enc: String = q
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "%20".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("spotify:search:{enc}")
}

#[cfg(target_os = "linux")]
pub fn poll_now_playing() -> Option<LinuxTrack> {
    let out = std::process::Command::new("playerctl")
        .args(["metadata", "--format", "{{playerName}}\t{{status}}\t{{title}}\t{{artist}}\t{{shuffle}}\t{{loop}}"])
        .output()
        .ok()?;
    parse_playerctl(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(target_os = "linux")]
pub fn player_cmd(args: &[&str]) {
    let _ = std::process::Command::new("playerctl").args(args).spawn();
}

#[cfg(target_os = "linux")]
pub fn open_spotify_search(query: &str) {
    let _ = std::process::Command::new("xdg-open").arg(spotify_search_uri(query)).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_playerctl_and_spotify_uri() {
        let t = parse_playerctl("spotify\tPlaying\tStarboy\tThe Weeknd\tOn\tTrack").unwrap();
        assert_eq!(t.app, "spotify");
        assert!(t.playing && t.shuffling);
        assert_eq!(spotify_search_uri("daft punk"), "spotify:search:daft%20punk");
    }
}
