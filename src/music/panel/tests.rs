//! Unit tests for `MusicPanel` lyrics, timing, formatting, and volume interaction.

use super::controls::{player_row, press_glow, step_volume};
use super::draw::{frame_interval, left_ms, wave_phase};
use super::lyrics_view::{MIN_LYRIC_DELAY_MS, NO_LYRICS, lyric_note};
use super::*;
use crate::controls::audio::AppVolume;
use crate::music::timeline::estimate_position;

pub(super) fn playing() -> MusicPanel {
    let (tx, _rx) = EventSender::new(Default::default());
    let mut m = MusicPanel::new(tx);
    m.snap = Some(MediaSnapshot {
        app_id: String::new(),
        title: "Evening over the hills".into(),
        artist: "The Paper Lanterns".into(),
        album: "Slow Roads".into(),
        playing: true,
        position_ms: 83_000,
        duration_ms: 214_000,
        updated_at_ms: now_ms(),
        rate: 1.0,
        art: None,
        ..Default::default()
    });
    m.art_accent = Some(Rgba(0xFF, 0xA8, 0x8C, 0xFF));
    m.volume = Some((0.62, false));
    m.lyrics_on = true;
    let line = |at_ms, text: &str| LyricLine { at_ms, text: text.into() };
    m.lyrics.push_back((
        ("Evening over the hills".into(), "The Paper Lanterns".into()),
        vec![line(80_000, "And the lights come on below"), line(88_000, "One by one by one")],
    ));
    m
}

#[test]
fn no_lyrics_note_shows_only_after_a_lookup_found_none() {
    let line = LyricLine { at_ms: 0, text: "la".into() };
    assert_eq!(lyric_note(true, Some(&Vec::new())), Some(NO_LYRICS));
    assert_eq!(lyric_note(true, Some(&vec![line])), None);
    assert_eq!(lyric_note(true, None), None);
    assert_eq!(lyric_note(false, Some(&Vec::new())), None);
}

#[test]
fn live_lyric_handles_before_first_mid_track_instrumental_and_last_line() {
    let l = |at_ms, text: &str| LyricLine { at_ms, text: text.into() };
    let lines = [
        l(5_000, "First line"),
        l(9_000, "   "),
        l(12_000, "Second line"),
        l(15_000, "Final line"),
    ];
    // Empty input yields nothing.
    assert_eq!(live_lyric(&[], 1_000), (None, None));
    // Before first timestamp: no line yet, one-shot wait until first line.
    assert_eq!(live_lyric(&lines, 2_000), (None, Some(3_000)));
    // Exact boundary on first line: shows line and exact wait to next.
    assert_eq!(live_lyric(&lines, 5_000), (Some("First line".into()), Some(4_000)));
    // Very close to next boundary: wait is clamped to MIN_LYRIC_DELAY_MS.
    assert_eq!(live_lyric(&lines, 8_950), (Some("First line".into()), Some(MIN_LYRIC_DELAY_MS)));
    // Empty/whitespace instrumental line falls back to None while still scheduling next.
    assert_eq!(live_lyric(&lines, 9_500), (None, Some(2_500)));
    // Last line has no next boundary.
    assert_eq!(live_lyric(&lines, 15_000), (Some("Final line".into()), None));
    assert_eq!(live_lyric(&lines, 25_000), (Some("Final line".into()), None));
}

#[test]
fn closed_island_live_lyric_requires_both_flags_and_playing() {
    let mut m = playing();
    // Disabled by default (closed_lyrics_on == false): no lyric or timer.
    let live = m.live().expect("playing");
    assert_eq!(live.lyric, None);
    assert_eq!(live.next_lyric_ms, None);

    // Both flags on while playing: populates current lyric and delay to next line.
    m.closed_lyrics_on = true;
    let live = m.live().expect("playing");
    assert_eq!(live.lyric.as_deref(), Some("And the lights come on below"));
    assert!(live.next_lyric_ms.is_some());

    // Main lyrics flag off: clears closed lyric even if closed_lyrics_on is true.
    m.lyrics_on = false;
    let live = m.live().expect("playing");
    assert_eq!(live.lyric, None);
    assert_eq!(live.next_lyric_ms, None);

    // Paused: live() itself is None.
    m.lyrics_on = true;
    m.snap.as_mut().unwrap().playing = false;
    assert!(m.live().is_none());
}

#[test]
fn redraws_fast_only_while_playing_or_a_press_fades() {
    assert_eq!(frame_interval(true, None), Some(FRAME_MS));
    assert_eq!(frame_interval(false, None), None);
    assert_eq!(frame_interval(false, Some(50)), Some(FRAME_MS));
    assert_eq!(frame_interval(false, Some(PRESS_MS + 1)), None);
}

#[test]
fn press_glow_fades_out() {
    assert_eq!(press_glow(0), Some(1.0));
    let mid = press_glow(PRESS_MS / 2).unwrap();
    assert!(mid > 0.0 && mid < 1.0);
    assert_eq!(press_glow(PRESS_MS), None);
}

#[test]
fn wave_phase_advances_with_time() {
    assert!(wave_phase(100) != wave_phase(400));
    assert!((0.0..std::f32::consts::TAU).contains(&wave_phase(123_456)));
}

#[test]
fn skipping_restarts_the_bar_at_once() {
    for a in [MusicAction::Next, MusicAction::Prev] {
        let mut s = MediaSnapshot {
            playing: true,
            position_ms: 90_000,
            duration_ms: 200_000,
            updated_at_ms: 1_000,
            rate: 1.0,
            ..Default::default()
        };
        local_update(&mut s, a, 5_000);
        assert_eq!(estimate_position(&s, 5_000), 0);
    }
}

#[test]
fn time_formats_as_minutes_and_hours() {
    // Both change at the same moment.
    assert_eq!((left_ms(10_700, 2_999), left_ms(10_700, 3_000), left_ms(0, 5)), (8_000, 7_000, 0));
    assert_eq!(fmt_time(0), "0:00");
    assert_eq!(fmt_time(187_400), "3:07");
    assert_eq!(fmt_time(3_725_000), "1:02:05");
}

#[test]
fn app_names_are_friendly() {
    assert_eq!(app_name("Spotify.exe"), "Spotify");
    assert_eq!(app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
    assert_eq!(app_name("Chrome"), "Chrome");
    assert_eq!(app_name("Opera.exe"), "Opera");
    assert_eq!(app_name("MSEdge"), "Edge");
    assert_eq!(app_name("308046B0AF4A39CB"), "Firefox");
    assert_eq!(app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), "Media Player");
    assert_eq!(app_name("vlc.exe"), "Vlc");
}

#[test]
fn the_player_row_is_found_by_program_name() {
    let app = |key: &str| AppVolume { key: key.into(), name: String::new(), level: 0.5, muted: false };
    let apps = vec![app(r"c:\apps\Spotify.exe"), app(r"c:\apps\chrome.exe"), app(r"c:\apps\msedge.exe"), app(r"c:\apps\firefox.exe")];
    let key = |id| player_row(&apps, id).map(|r| r.key.as_str());
    assert_eq!(key("Spotify.exe"), Some(r"c:\apps\Spotify.exe"));
    assert_eq!(key("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), Some(r"c:\apps\Spotify.exe"));
    assert_eq!(key("Chrome"), Some(r"c:\apps\chrome.exe"));
    assert_eq!(key("MSEdge"), Some(r"c:\apps\msedge.exe"));
    assert_eq!(key("308046B0AF4A39CB"), Some(r"c:\apps\firefox.exe"));
    assert_eq!(key("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), None);
    assert_eq!(key(""), None);
}

#[test]
fn step_volume_moves_by_two_percent_per_notch_and_clamps() {
    assert!((step_volume(0.50, 120) - 0.52).abs() < 1e-6);
    assert!((step_volume(0.50, -120) - 0.48).abs() < 1e-6);
    assert!((step_volume(0.50, 60) - 0.51).abs() < 1e-6);
    assert_eq!(step_volume(0.01, -120), 0.0);
    assert_eq!(step_volume(0.99, 120), 1.0);
}

#[test]
fn scrolling_over_the_music_volume_bar_changes_and_unmutes_volume() {
    let mut m = playing();
    m.volume = Some((0.50, true));
    m.volume_bar = Some(RectF { x: 100.0, y: 60.0, w: 120.0, h: 22.0 });
    // Outside the volume bar: wheel does nothing.
    m.on_hover(10.0, 10.0);
    assert!(!m.on_wheel(120));
    assert_eq!(m.volume, Some((0.50, true)));
    // Inside the volume bar: scroll up raises level and unmutes.
    m.on_hover(150.0, 70.0);
    assert!(m.on_wheel(120));
    let (lvl, muted) = m.volume.unwrap();
    assert!((lvl - 0.52).abs() < 1e-6);
    assert!(!muted);
    // Fractional scroll down works and clamps at 0.0.
    assert!(m.on_wheel(-60));
    assert!((m.volume.unwrap().0 - 0.51).abs() < 1e-6);
    m.volume = Some((0.01, false));
    assert!(m.on_wheel(-120));
    assert_eq!(m.volume.unwrap().0, 0.0);
}

#[test]
fn spotify_session_exposes_shuffle_repeat_and_search_controls() {
    let mut m = playing();
    if let Some(s) = &mut m.snap {
        s.app_id = "Spotify.exe".into();
        s.can_shuffle = true;
        s.can_repeat = true;
    }
    let mut hits = Vec::new();
    crate::ui::painter::shot::clear("spotify-controls", 528, 202, |p| {
        m.draw(p, RectF { x: 0.0, y: 0.0, w: 528.0, h: 202.0 }, &mut hits);
    });
    assert!(hits.iter().any(|h| h.action == Action::Music(MusicAction::ToggleShuffle)));
    assert!(hits.iter().any(|h| h.action == Action::Music(MusicAction::CycleRepeat)));
    assert!(hits.iter().any(|h| h.action == Action::Music(MusicAction::ToggleSearch)));

    m.apply_local(MusicAction::ToggleShuffle);
    assert!(m.snap.as_ref().unwrap().shuffle);
    m.apply_local(MusicAction::CycleRepeat);
    assert_eq!(m.snap.as_ref().unwrap().repeat, crate::music::RepeatMode::All);
    m.apply_local(MusicAction::CycleRepeat);
    assert_eq!(m.snap.as_ref().unwrap().repeat, crate::music::RepeatMode::One);
    m.apply_local(MusicAction::CycleRepeat);
    assert_eq!(m.snap.as_ref().unwrap().repeat, crate::music::RepeatMode::Off);
}
