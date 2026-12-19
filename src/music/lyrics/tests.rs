//! Unit tests for LRC parsing, timestamp matching, and video-title cleaning.

use super::client::{lookup, strip_noise};
use super::*;

fn l(at_ms: u32, text: &str) -> LyricLine {
    LyricLine { at_ms, text: text.into() }
}

#[test]
fn video_titles_are_cleaned_into_song_and_artist() {
    let c = |t: &str, a: &str| clean_terms(t, a);
    assert_eq!(c("Ariana Grande - 7 rings (Official Video)", "ArianaGrandeVevo"), ("7 rings".into(), "Ariana Grande".into()));
    assert_eq!(c("Blinding Lights [Official Audio]", "The Weeknd - Topic"), ("Blinding Lights".into(), "The Weeknd".into()));
    assert_eq!(c("Dark Romance | Playlist", "Beautii"), ("Dark Romance".into(), "Beautii".into()));
    assert_eq!(c("Yesterday", "The Beatles"), ("Yesterday".into(), "The Beatles".into()));
}

#[test]
fn parses_multiple_stamps_per_line() {
    let v = parse_lrc("[00:12.50][01:02]Chorus\n[00:05.1] Verse one ");
    assert_eq!(v, [l(5_100, "Verse one"), l(12_500, "Chorus"), l(62_000, "Chorus")]);
}

#[test]
fn ignores_metadata_tags() {
    let v = parse_lrc("[ar:Someone]\n[ti:Song]\n[length: 03:20]\n[00:01.00]Hi\nno stamp here");
    assert_eq!(v, [l(1_000, "Hi")]);
}

#[test]
fn stamps_outside_the_timeline_do_not_wrap_to_the_start() {
    let v = parse_lrc("[71582:47.295]last\n[71582:47.296]overflow\n[00:01]first");
    assert_eq!(v, [l(1_000, "first"), l(u32::MAX, "last")]);
    assert_eq!(parse_stamp("4294967295:59"), None);
}

#[test]
fn three_digit_fractions_are_milliseconds() {
    assert_eq!(parse_lrc("[00:01.250]x"), [l(1_250, "x")]);
}

#[test]
fn current_line_before_first_is_none() {
    let v = [l(5_000, "a"), l(9_000, "b")];
    assert_eq!(current_line(&v, 4_999), None);
    assert_eq!(current_line(&[], 10), None);
}

#[test]
fn current_line_picks_last_started() {
    let v = [l(5_000, "a"), l(9_000, "b"), l(12_000, "c")];
    assert_eq!(current_line(&v, 5_000), Some(0));
    assert_eq!(current_line(&v, 11_999), Some(1));
    assert_eq!(current_line(&v, 99_000), Some(2));
}

#[test]
fn a_bom_does_not_hide_the_first_line() {
    let lines = parse_lrc("\u{feff}[00:01]one\r\n[00:02]two");
    assert_eq!(lines, [l(1000, "one"), l(2000, "two")]);
}

#[test]
fn repeated_stamps_with_spaces_share_the_same_text() {
    let lines = parse_lrc("[00:07] \t[00:03] Chorus\n[00:09] [Outro]");
    assert_eq!(lines, [l(3000, "Chorus"), l(7000, "Chorus"), l(9000, "[Outro]")]);
}

#[test]
fn only_digits_make_up_a_timestamp() {
    for bad in ["+1:02", "01:+2", "1:02.", "1:2.3x", "01:60", "01:12.３"] {
        assert_eq!(parse_stamp(bad), None, "{bad}");
    }
    assert_eq!(parse_stamp("1:02.3456"), Some(62_345));
}

#[test]
fn an_offset_applies_to_the_whole_track_even_after_the_first_verse() {
    assert_eq!(parse_lrc("[00:01]one\n[offset:+250]\n[00:02]two"), [l(750, "one"), l(1750, "two")]);
    assert_eq!(parse_lrc("[offset:-500]\n[00:01]one"), [l(1500, "one")]);
    assert_eq!(parse_lrc("[offset:bad]\n[00:01]one"), [l(1000, "one")]);
    assert_eq!(parse_lrc("[offset:1500]\n[00:01]one"), [l(0, "one")]);
}

#[test]
fn the_last_line_at_zero_wins_after_an_offset() {
    let lines = parse_lrc("[offset:2000]\n[00:02]b\n[00:01]a\n[00:03]c");
    assert_eq!(current_line(&lines, 0), Some(1));
    assert_eq!(lines[1].text, "b");
    assert_eq!(current_line(&lines, 1000), Some(2));
    assert_eq!(current_line(&lines, 999), Some(1));
    assert_eq!(parse_lrc("[offset:-1]\n[71582:47.295]x"), [l(u32::MAX, "x")]);
}

#[test]
fn short_video_markers_only_match_whole_words() {
    assert_eq!(strip_noise("Song (Birthday Mix) [HD]"), "Song (Birthday Mix)");
    assert_eq!(strip_noise("Song (Nightdrive) [4K MV]"), "Song (Nightdrive)");
    assert_eq!(strip_noise("Song [Official Visualizer]"), "Song");
}

#[test]
fn a_later_hyphen_in_a_track_name_does_not_replace_the_artist() {
    let (song, artist) = clean_terms("Ada — June - Live (Official Audio)", "channel");
    assert_eq!(artist, "Ada");
    assert_eq!(song, "June - Live");
}

#[test]
fn a_suffix_without_an_artist_does_not_make_the_query_empty() {
    assert_eq!(clean_terms("Song [HD]", "VEVO"), ("Song".into(), "VEVO".into()));
    assert_eq!(clean_terms("Song", "AdaVeVo"), ("Song".into(), "Ada".into()));
    assert_eq!(clean_terms("Song", "Ada - Topic"), ("Song".into(), "Ada".into()));
}

mod live {
    use super::*;

    /// Network check, run by hand: `cargo test live_lookup -- --ignored`.
    #[test]
    #[ignore]
    fn live_lookup_finds_a_well_known_song() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let q = TrackQuery {
            key: ("Bohemian Rhapsody".into(), "Queen".into()),
            album: "A Night at the Opera".into(),
            duration_ms: 354_000,
        };
        let lines = lookup(&q).expect("request works");
        assert!(lines.len() > 20, "got {} lines", lines.len());
    }
}
