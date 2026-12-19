//! Layout, glyph geometry, hover-light, and snapshot rendering tests for `MusicPanel`.

use super::controls::{CONTROLS_CY, ON_ACCENT, PLAY_FROM_RIGHT, PLAY_R, draw_controls, ink_on, skip_sides};
use super::draw::{eq_bars, row_boxes};
use super::tests::playing;
use super::*;
use crate::ui::painter::shot;

#[test]
#[ignore = "a picture for the README"]
fn picture_music() {
    let mut m = playing();
    shot::tab(PanelId::Music, |p, area, hits| {
        m.art = Some(shot::landscape(p, 320, 320, 0));
        m.draw(p, area, hits);
    });
}

#[test]
fn the_title_ends_well_before_the_buttons_at_any_width() {
    for w in [488.0, 504.0, 640.0, 760.0] {
        let area = RectF { x: 16.0, y: 46.0, w, h: 200.0 };
        let (art, text, ctl) = row_boxes(area, 60.0);
        let first_button = ctl.x + ctl.w - PREV_FROM_RIGHT - BUTTON_R;
        assert!(text.x + text.w + TEXT_GAP <= first_button, "{w}");
        assert!(text.x >= art.x + art.w + 16.0 && ctl.x + ctl.w <= area.x + area.w, "{w}");
    }
}

#[test]
fn the_light_on_the_play_button_is_a_ring_around_it() {
    let area = RectF { x: 0.0, y: 0.0, w: 500.0, h: 200.0 };
    shot::take("music-light", 500, 200, |p| {
        let mut hits = Vec::new();
        p.keep_shapes();
        draw_controls(p, area, true, p.theme.accent, None, &mut hits);
        let shapes = p.take_shapes();
        let (x, y) = (area.w - PLAY_FROM_RIGHT, CONTROLS_CY);
        let (light, radius) = crate::ui::hover::target(&hits, &shapes, area, x, y).unwrap();
        assert_eq!((light.x + radius, light.y + radius), (x, y), "around the button's centre");
        assert_eq!((light.w, light.h), (2.0 * radius, 2.0 * radius), "a circle");
        assert!(radius > PLAY_R, "it can be seen around the button");
        // Clear of the buttons beside it and the volume bar under it.
        assert!(hits.iter().all(|h| h.rect == light || h.rect.x + h.rect.w <= light.x || h.rect.x >= light.x + light.w));
        assert!(light.y >= 0.0 && light.y + light.h <= ART - 21.0);
    });
}

#[test]
fn the_play_button_icon_reads_on_light_and_dark_colours() {
    assert_eq!(ink_on(Rgba(0xFF, 0xA8, 0x8C, 0xFF)), ON_ACCENT);
    assert_eq!(ink_on(Rgba(0x2B, 0xE4, 0xEA, 0xFF)), ON_ACCENT);
    assert_eq!(ink_on(Rgba(0x5A, 0x2D, 0x82, 0xFF)), Rgba(0xFF, 0xFF, 0xFF, 0xFF));
}

#[test]
fn the_weight_of_the_skip_icons_is_in_the_middle_of_their_light() {
    for dir in [-1.0, 1.0] {
        // A triangle's weight is a third of the way from its flat side.
        let weight = skip_sides(100.0, 9.0, dir).iter().map(|x| x + dir * 3.0).sum::<f32>() / 2.0;
        assert!((weight - 100.0).abs() < 0.001, "{dir}: {weight}");
    }
}

#[test]
fn the_badge_bars_move_while_playing_and_rest_when_paused() {
    let rest = eq_bars(None);
    assert!(rest.iter().all(|h| *h == rest[0]));
    let (a, b) = (eq_bars(Some(0.4)), eq_bars(Some(2.1)));
    assert_ne!(a, b);
    assert!(a.iter().chain(&b).all(|h| (0.25..=1.0).contains(h)));
}

#[test]
#[ignore = "a picture to look at"]
fn picture_music_long_title_paused() {
    let mut m = playing();
    if let Some(s) = m.snap.as_mut() {
        s.title = "Evening over the hills (the long version, live)".into();
        s.playing = false;
        s.app_id = "Spotify.exe".into();
    }
    shot::tab_as("tab-music-paused", PanelId::Music, |p, area, hits| {
        m.art = Some(shot::landscape(p, 320, 320, 0));
        m.draw(p, area, hits);
    });
}

/// The wave once round, a picture every 40 ms. It goes by the clock, so
/// each waits a whole round and those 40 ms.
#[test]
#[ignore = "for scripts/film.py; takes a minute"]
fn film_music() {
    // As in the app: the music service needs COM on the thread that drops it.
    let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
    let mut m = playing();
    let start = std::time::Instant::now();
    for i in 0..(WAVE_PERIOD_MS / 40) {
        let at = std::time::Duration::from_millis(i * (WAVE_PERIOD_MS + 40));
        std::thread::sleep(at.saturating_sub(start.elapsed()));
        shot::tab_as(&format!("film-music-{i:03}"), PanelId::Music, |p, area, hits| {
            m.art = Some(shot::landscape(p, 320, 320, 0));
            m.snap.as_mut().unwrap().updated_at_ms = now_ms();
            m.draw(p, area, hits);
        });
    }
}
