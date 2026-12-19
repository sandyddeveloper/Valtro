//! Unit tests for GSMTC timeline parsing and player metadata normalization.

use super::snapshot::{TICKS_PER_MS, artist_and_album, parse_timeline};

const APPLE: &str = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App";

#[test]
fn timeline_falls_back_to_seek_bounds_when_end_time_is_zero() {
    assert_eq!(parse_timeline(0, 0, 0, 180_000 * TICKS_PER_MS, 45_000 * TICKS_PER_MS), (45_000, 180_000, 0));
    assert_eq!(parse_timeline(10 * TICKS_PER_MS, 100 * TICKS_PER_MS, 0, 0, 40 * TICKS_PER_MS), (30, 90, 10 * TICKS_PER_MS));
    assert_eq!(parse_timeline(0, 0, 0, 0, 0), (0, 0, 0));
}

#[test]
fn apple_music_artist_and_album_are_told_apart() {
    // Apple Music for Windows sends "Artist — Album" as the artist and
    // leaves the album empty.
    let got = artist_and_album(APPLE, "Queen \u{2014} A Night at the Opera", "");
    assert_eq!(got, ("Queen".to_string(), "A Night at the Opera".to_string()));
    let got = artist_and_album(APPLE, "Queen \u{2013} Jazz", "");
    assert_eq!(got, ("Queen".to_string(), "Jazz".to_string()));
}

#[test]
fn other_artists_and_apps_are_left_as_they_are() {
    let keep = |id: &str, a: &str, b: &str| artist_and_album(id, a, b) == (a.to_string(), b.to_string());
    assert!(keep(APPLE, "AC-DC", ""));
    assert!(keep(APPLE, "Queen \u{2014} Live", "Live Killers"));
    assert!(keep("Spotify.exe", "Queen \u{2014} Jazz", ""));
}
