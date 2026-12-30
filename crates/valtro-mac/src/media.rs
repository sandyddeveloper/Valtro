//! macOS Spotify & Apple Music playback polling, transport control, and search URI dispatch.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MacTrack {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub shuffling: bool,
    pub repeating: bool,
}

/// Parses `app\tstate\ttitle\tartist\tshuffle\trepeat` returned by macOS AppleScript polling.
pub fn parse_track_line(line: &str) -> Option<MacTrack> {
    let mut parts = line.trim().split('\t');
    let app = parts.next()?.to_string();
    let state = parts.next()?;
    let title = parts.next().unwrap_or("").to_string();
    let artist = parts.next().unwrap_or("").to_string();
    let shuffling = parts.next().unwrap_or("false").eq_ignore_ascii_case("true");
    let repeating = parts.next().unwrap_or("false").eq_ignore_ascii_case("true");
    if title.is_empty() && artist.is_empty() {
        return None;
    }
    Some(MacTrack {
        app,
        title,
        artist,
        playing: state.eq_ignore_ascii_case("playing"),
        shuffling,
        repeating,
    })
}

/// Builds the Spotify deep-link search URI (`spotify:search:<encoded>`).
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

#[cfg(target_os = "macos")]
pub fn poll_now_playing() -> Option<MacTrack> {
    let script = r#"
if application "Spotify" is running then
    tell application "Spotify"
        set st to player state as string
        if st is "playing" or st is "paused" then
            return "Spotify" & tab & st & tab & (name of current track) & tab & (artist of current track) & tab & (shuffling as string) & tab & (repeating as string)
        end if
    end tell
end if
if application "Music" is running then
    tell application "Music"
        set st to player state as string
        if st is "playing" or st is "paused" then
            return "Apple Music" & tab & st & tab & (name of current track) & tab & (artist of current track) & tab & (shuffle enabled as string) & tab & ((song repeat as string) is not "off")
        end if
    end tell
end if
return ""
"#;
    let out = std::process::Command::new("osascript").args(["-e", script]).output().ok()?;
    parse_track_line(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(target_os = "macos")]
pub fn open_spotify_search(query: &str) {
    let uri = spotify_search_uri(query);
    let _ = std::process::Command::new("open").arg(uri).spawn();
}

#[cfg(target_os = "macos")]
pub fn player_command(app: &str, cmd: &str) {
    let target = if app == "Apple Music" { "Music" } else { "Spotify" };
    let script = format!("tell application \"{target}\" to {cmd}");
    let _ = std::process::Command::new("osascript").args(["-e", &script]).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotify_search_uri_encodes_spaces_and_special_chars() {
        assert_eq!(spotify_search_uri("  midnight city "), "spotify:search:midnight%20city");
        assert_eq!(spotify_search_uri(""), "spotify:");
    }

    #[test]
    fn parses_track_line_fields() {
        let t = parse_track_line("Spotify\tplaying\tMidnight City\tM83\ttrue\tfalse").unwrap();
        assert_eq!(t.app, "Spotify");
        assert!(t.playing && t.shuffling && !t.repeating);
    }
}
