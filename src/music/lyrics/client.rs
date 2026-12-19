//! LRCLIB lookup client and video-title term normalization.

use super::{LyricLine, TrackQuery, parse_lrc};
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::net::{Net, url_encode};

const LRCLIB_API: &str = "https://lrclib.net/api";
/// A search hit must be this close to the track length to count.
const DURATION_SLACK_MS: u64 = 3_000;
/// Words that mark a bracketed part of a video title as noise, as in
/// "(Official Video)" or "[Lyrics]".
const TITLE_NOISE: [&str; 6] = ["official", "video", "audio", "lyric", "visuali", "remaster"];

/// Fetches synced lyrics once in the background and sends
/// `AppEvent::Lyrics` (empty lines when there are none or on any error).
pub fn fetch(tx: EventSender, q: TrackQuery) {
    crate::net::spawn("lyrics", move || {
        let lines = lookup(&q).unwrap_or_else(|e| {
            log::debug(&format!("lyrics lookup failed: {e}"));
            Vec::new()
        });
        tx.send(AppEvent::Lyrics { key: q.key, lines });
    });
}

fn synced(v: &serde_json::Value) -> Option<Vec<LyricLine>> {
    let lines = parse_lrc(v.get("syncedLyrics")?.as_str()?);
    (!lines.is_empty()).then_some(lines)
}

pub(super) fn strip_noise(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(['(', '[']) {
        let close = if rest.as_bytes()[i] == b'(' { ')' } else { ']' };
        let Some(j) = rest[i..].find(close) else { break };
        let inner = rest[i + 1..i + j].to_lowercase();
        out.push_str(&rest[..i]);
        let short = inner.split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "hd" | "4k" | "mv"));
        if !short && !TITLE_NOISE.iter().any(|w| inner.contains(w)) {
            out.push_str(&rest[i..=i + j]);
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Song and artist from a video-style title: "Artist - Song (Official
/// Video)" by channel "ArtistVEVO" becomes ("Song", "Artist"). Used for a
/// second search when the plain title and artist find nothing.
pub fn clean_terms(title: &str, artist: &str) -> (String, String) {
    let mut t = strip_noise(title);
    if let Some((left, _)) = t.split_once(" | ") {
        t = left.trim().to_string();
    }
    let mut a = artist.trim().trim_end_matches(" - Topic").to_string();
    if a.len() > 4 && a.to_ascii_lowercase().ends_with("vevo") {
        a.truncate(a.len() - 4);
        a = a.trim().to_string();
    }
    if let Some((left, right)) = [" - ", " – ", " — "]
        .iter()
        .filter_map(|sep| t.split_once(sep))
        .min_by_key(|(left, _)| left.len())
    {
        a = left.trim().to_string();
        t = right.trim().to_string();
    }
    (t, a)
}

/// Encapsulates LRCLIB HTTP queries for exact match and duration-filtered search.
struct LyricsClient {
    net: Net,
}

impl LyricsClient {
    fn new() -> windows::core::Result<Self> {
        Ok(Self { net: Net::new()? })
    }

    fn search(&self, title: &str, artist: &str, duration_ms: u64) -> windows::core::Result<Vec<LyricLine>> {
        let url = format!("{LRCLIB_API}/search?artist_name={}&track_name={}", url_encode(artist), url_encode(title));
        let Some(serde_json::Value::Array(hits)) = self.net.json(&url)? else { return Ok(Vec::new()) };
        let close = |h: &&serde_json::Value| {
            let d = h.get("duration").and_then(|d| d.as_f64()).unwrap_or(0.0) * 1000.0;
            duration_ms == 0 || (d - duration_ms as f64).abs() <= DURATION_SLACK_MS as f64
        };
        Ok(hits.iter().filter(close).find_map(synced).unwrap_or_default())
    }

    fn lookup(&self, q: &TrackQuery) -> windows::core::Result<Vec<LyricLine>> {
        let (title, artist) = (&q.key.0, &q.key.1);
        let exact = format!(
            "{LRCLIB_API}/get?artist_name={}&track_name={}&album_name={}&duration={}",
            url_encode(artist),
            url_encode(title),
            url_encode(&q.album),
            q.duration_ms / 1000
        );
        if let Some(lines) = self.net.json(&exact)?.as_ref().and_then(synced) {
            return Ok(lines);
        }
        let found = self.search(title, artist, q.duration_ms)?;
        if !found.is_empty() {
            return Ok(found);
        }
        let (t, a) = clean_terms(title, artist);
        if (t.as_str(), a.as_str()) == (title.as_str(), artist.as_str()) || t.is_empty() {
            return Ok(found);
        }
        self.search(&t, &a, q.duration_ms)
    }
}

pub(super) fn lookup(q: &TrackQuery) -> windows::core::Result<Vec<LyricLine>> {
    LyricsClient::new()?.lookup(q)
}
