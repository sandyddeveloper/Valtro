//! Unit tests for media position estimation, session picking, and art retries.

use super::*;

fn session(id: &str, playing: bool, last_active_ms: u64) -> SessionState {
    SessionState::new(id, playing, last_active_ms)
}

fn snap(playing: bool, pos: u64, dur: u64, at: u64, rate: f64) -> MediaSnapshot {
    MediaSnapshot { playing, position_ms: pos, duration_ms: dur, updated_at_ms: at, rate, ..Default::default() }
}

#[test]
fn the_chosen_player_is_shown_even_while_another_plays() {
    let list = [session("Chrome", true, 50), session("ytm.exe", false, 10), session("ytm.exe", false, 20)];
    assert_eq!(prefer(&list, "YTM.exe"), Some(2));
    assert_eq!(prefer(&list, ""), None);
    assert_eq!(prefer(&list, "Spotify.exe"), None, "not open: the usual rule picks");
    let both = [session("ytm.exe", false, 90), session("ytm.exe", true, 10)];
    assert_eq!(prefer(&both, "ytm.exe"), Some(1), "its playing session first");
}

#[test]
fn art_is_looked_at_a_few_times_after_each_new_track() {
    assert!(art_retry_due(0));
    assert!(art_retry_due(ART_RETRIES - 1));
    assert!(!art_retry_due(ART_RETRIES));
}

#[test]
fn the_last_tracks_picture_is_not_taken_for_the_new_ones() {
    let (old, new) = ("old", "new");
    // The browser still gives the old picture: none for now.
    assert_eq!(choose_art(Some(old), None, Some(&old), false), None);
    // Then the new one.
    assert_eq!(choose_art(Some(new), None, Some(&old), false), Some(new));
    // Still the same at the last look: the new track has the same picture.
    assert_eq!(choose_art(Some(old), None, Some(&old), true), Some(old));
    // Nothing read this time: what is shown stays.
    assert_eq!(choose_art(None, Some(new), Some(&old), false), Some(new));
    assert_eq!(choose_art(Some(new), None, None, false), Some(new));
}

#[test]
fn small_late_corrections_never_tick_the_time_backwards() {
    // A report arriving late pulls the estimate back 300 ms: hold.
    assert_eq!(steady_position(Some(69_100), 68_800, true), 69_100);
    // Caught up again: follow the estimate.
    assert_eq!(steady_position(Some(69_100), 69_400, true), 69_400);
    // A real seek back moves at once.
    assert_eq!(steady_position(Some(69_100), 30_000, true), 30_000);
    // Paused, or nothing shown yet: the estimate as is.
    assert_eq!(steady_position(Some(69_100), 68_800, false), 68_800);
    assert_eq!(steady_position(None, 68_800, true), 68_800);
}

#[test]
fn paused_position_does_not_advance() {
    assert_eq!(estimate_position(&snap(false, 30_000, 200_000, 1_000, 1.0), 61_000), 30_000);
}

#[test]
fn playing_advances_by_elapsed_times_rate() {
    assert_eq!(estimate_position(&snap(true, 30_000, 200_000, 1_000, 1.0), 11_000), 40_000);
    assert_eq!(estimate_position(&snap(true, 30_000, 200_000, 1_000, 2.0), 11_000), 50_000);
}

#[test]
fn position_clamps_to_duration() {
    assert_eq!(estimate_position(&snap(true, 190_000, 200_000, 0, 1.0), 60_000), 200_000);
}

#[test]
fn clock_before_update_does_not_go_backwards() {
    assert_eq!(estimate_position(&snap(true, 5_000, 200_000, 10_000, 1.0), 9_000), 5_000);
}

#[test]
fn picker_prefers_playing_session_over_windows_current() {
    let list = [session("spotify", false, 50), session("chrome", true, 10)];
    assert_eq!(pick_session(&list, Some("spotify")), Some(1));
}

#[test]
fn picker_takes_most_recently_started_of_several_playing() {
    let list = [session("a", true, 10), session("b", true, 90), session("c", true, 40)];
    assert_eq!(pick_session(&list, None), Some(1));
}

#[test]
fn picker_falls_back_to_current_then_most_recent() {
    let list = [session("a", false, 10), session("b", false, 90)];
    assert_eq!(pick_session(&list, Some("a")), Some(0));
    assert_eq!(pick_session(&list, None), Some(1));
    assert_eq!(pick_session(&[], None), None);
}

#[test]
fn non_finite_rates_cannot_jump_to_the_end_or_reset_the_time() {
    for rate in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -1.0, 0.0] {
        let track = snap(true, 4200, 8000, 50, rate);
        assert_eq!(estimate_position(&track, 50), 4200);
        assert_eq!(estimate_position(&track, 1050), 4200);
    }
}

#[test]
fn large_stream_positions_keep_their_low_bits_and_saturate() {
    let pos = (1u64 << 53) + 1;
    assert_eq!(estimate_position(&snap(false, pos, 0, 0, 1.0), 5), pos);
    assert_eq!(estimate_position(&snap(true, pos, 0, 0, 0.5), 3), pos + 1);
    assert_eq!(estimate_position(&snap(true, u64::MAX - 1, 0, 0, 2.0), 3), u64::MAX);
}

#[test]
fn the_current_player_wins_a_tie_regardless_of_enumeration_order() {
    let mut players = [session("music", true, 80), session("browser", true, 80)];
    assert_eq!(pick_session(&players, Some("music")), Some(0));
    players.reverse();
    assert_eq!(pick_session(&players, Some("music")), Some(1));
    players[0].last_active_ms += 1;
    assert_eq!(pick_session(&players, Some("music")), Some(0));
}

#[test]
fn a_case_change_does_not_lose_the_current_application() {
    let list = [session("Tunes.EXE", false, 1), session("other", false, 2)];
    assert_eq!(pick_session(&list, Some("tunes.exe")), Some(0));
    assert_eq!(pick_session(&list, Some("closed")), Some(1));
}

#[test]
fn a_paused_current_session_does_not_win_against_active_playback() {
    let list = [session("browser", false, 100), session("music", true, 2), session("other", true, 1)];
    assert_eq!(pick_session(&list, Some("browser")), Some(1));
    assert_eq!(pick_session(&list, None), Some(1));
    assert_eq!(pick_session(&[], Some("browser")), None);
}

#[test]
fn a_seek_just_beyond_the_jitter_window_moves_immediately() {
    let last = 10_000;
    let edge = last - BACK_JITTER_MS;
    assert_eq!(steady_position(Some(last), edge, true), last);
    assert_eq!(steady_position(Some(last), edge - 1, true), edge - 1);
    assert_eq!(steady_position(Some(last), edge, false), edge);
    assert_eq!(steady_position(Some(last), last + 1, true), last + 1);
}

#[test]
fn a_stale_thumbnail_cannot_replace_new_art_during_retries() {
    let old = "previous";
    let mut shown = Some("current");
    for attempt in 0..ART_RETRIES {
        assert!(art_retry_due(attempt));
        shown = choose_art(Some(old), shown, Some(&old), false);
        assert_eq!(shown, Some("current"));
    }
    assert_eq!(choose_art(None, shown, Some(&old), true), Some("current"));
    assert_eq!(choose_art(Some("better"), shown, Some(&old), true), Some("better"));
}
