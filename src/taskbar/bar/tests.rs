use windows::Foundation::Numerics::Vector2;

use super::draw::{hit_at, hits_of, rim_path};
use super::draw_items::{logo_colours, mic_look, net_look, tray_highlight};
use super::layout_paint::cell_on_screen;
use super::types::{
    BarHit, BarScene, DOCK_RADIUS, GLYPH_MIC, GLYPH_MIC_OFF, GLYPH_SOUND, GLYPH_SOUND_MUTED, GLYPH_WIFI, GLYPH_WIFI_1, GLYPH_WIFI_3, GLYPH_WIRED,
    MUTED, Mic, Net, SHOULDER, Sound, TaskCell, chevron_glyph, flat, whole_px_dip,
};
use super::window::{contains, offset_in, region_in, settles_in};
use crate::config::{Rgba, StartLogo, Theme};
use crate::layout::{RectF, RectI};
use crate::taskbar::geometry::Side;
use crate::taskbar::hide::Place;
use crate::taskbar::layout::{BUTTON_W, Contents, TRAY_W, layout_dock};

const MIC_TEST_ACCENT: Rgba = Rgba(1, 2, 3, 0xFF);

#[test]
fn the_network_button_shows_its_signal() {
    let t = Theme::default();
    assert_eq!(net_look(Net::Wifi(Some(4)), &t).0, GLYPH_WIFI);
    assert_eq!(net_look(Net::Wifi(None), &t).0, GLYPH_WIFI);
    assert_eq!(net_look(Net::Wifi(Some(1)), &t).0, GLYPH_WIFI_1);
    assert_eq!(net_look(Net::Wifi(Some(3)), &t).0, GLYPH_WIFI_3);
    assert_eq!(net_look(Net::Wired, &t), (GLYPH_WIRED, t.text));
    assert_eq!(net_look(Net::Offline, &t), (GLYPH_WIFI, t.subtext));
}

#[test]
fn a_full_width_dock_lies_flat_on_the_edge_with_square_corners() {
    assert_eq!(flat(true, 8.0), (0.0, 0.0), "like Windows' own taskbar (#37)");
    assert_eq!(flat(false, 8.0), (8.0, DOCK_RADIUS));
}

#[test]
fn the_speaker_shows_the_level_in_waves_and_a_cross_when_muted() {
    let at = |level, muted| Sound::of(level, muted).glyph();
    assert_eq!(at(0.5, true), GLYPH_SOUND_MUTED);
    assert_eq!(at(0.0, false), GLYPH_SOUND[0]);
    assert_eq!(at(0.2, false), GLYPH_SOUND[1]);
    assert_eq!(at(0.5, false), GLYPH_SOUND[2]);
    assert_eq!(at(1.0, false), GLYPH_SOUND[3]);
    assert_eq!(Sound::of(0.50, false), Sound::of(0.52, false));
    assert_ne!(Sound::of(0.50, false), Sound::of(0.50, true));
}

#[test]
fn tray_highlights_follow_the_dock_height_on_each_edge() {
    for side in [Side::Bottom, Side::Top, Side::Left, Side::Right] {
        for (across, expected) in [(30.0, 30.0), (40.0, 34.0), (48.0, 40.0), (76.0, 68.0)] {
            for along in [26.0, TRAY_W, 48.0, 74.0] {
                let (w, h) = if side.is_vertical() { (across, along) } else { (along, across) };
                let cell = RectF { x: 31.5, y: 12.0, w, h };
                let hl = tray_highlight(cell, side);
                let (len, thickness) = if side.is_vertical() { (hl.h, hl.w) } else { (hl.w, hl.h) };
                assert_eq!(thickness, expected);
                assert_eq!(len, along - if along > TRAY_W { 6.0 } else { 4.0 });
                assert_eq!(hl.x + hl.w / 2.0, cell.x + w / 2.0);
                assert_eq!(hl.y + hl.h / 2.0, cell.y + h / 2.0);
            }
        }
    }
}

#[test]
fn the_start_logo_takes_the_accent_or_windows_blue() {
    assert_eq!(logo_colours(StartLogo::Accent, MIC_TEST_ACCENT), [MIC_TEST_ACCENT; 4]);
    let blue = logo_colours(StartLogo::Windows, MIC_TEST_ACCENT);
    assert!(blue[0].2 >= blue[1].2 && blue[1].2 >= blue[3].2);
    assert!(blue[0].1 > blue[3].1);
    assert!(blue.iter().all(|c| c.2 > c.0 && c.3 == 0xFF));
}

#[test]
fn the_rim_runs_round_both_corners_without_a_gap() {
    let body = RectF { x: 2.0, y: 10.0, w: 40.0, h: 200.0 };
    for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
        let pts = rim_path(body, 14.0, 0.5, side);
        let at = |v: &Vector2| match side {
            Side::Left => (42.0 - v.x, v.y - 10.0, 200.0),
            Side::Right => (v.x - 2.0, v.y - 10.0, 200.0),
            Side::Top => (210.0 - v.y, v.x - 2.0, 40.0),
            Side::Bottom => (v.y - 10.0, v.x - 2.0, 40.0),
        };
        let (first, last) = (at(&pts[0]), at(&pts[pts.len() - 1]));
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        assert!(near(first.0, 14.0) && near(first.1, 0.5), "{side:?} {first:?}");
        assert!(near(last.0, 14.0) && near(last.1, last.2 - 0.5), "{side:?} {last:?}");
        assert!(pts.iter().map(at).any(|(d, a, _)| near(d, 0.5) && near(a, 14.0)), "{side:?}");
        for (d, a, len) in pts.iter().map(at) {
            let into = a.min(len - a);
            if d < 14.0 && into < 14.0 {
                let r = ((14.0 - d).powi(2) + (14.0 - into).powi(2)).sqrt();
                assert!((r - 13.5).abs() < 1e-3, "{side:?} {r}");
            }
        }
    }
}

#[test]
fn shoulders_meet_the_body_on_a_whole_pixel_at_every_scale() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25] {
        let px = whole_px_dip(SHOULDER, scale) * scale;
        assert!((px - px.round()).abs() < 1e-3, "{scale}: {px}");
        assert!((px - SHOULDER * scale).abs() <= 0.51, "{scale}: {px}");
    }
}

#[test]
fn the_chevron_points_into_the_screen_and_back_when_open() {
    let (up, down, left, right) = ('\u{E96D}', '\u{E96E}', '\u{E96F}', '\u{E970}');
    assert_eq!(chevron_glyph(Side::Bottom, false), up);
    assert_eq!(chevron_glyph(Side::Bottom, true), down);
    assert_eq!(chevron_glyph(Side::Top, false), down);
    assert_eq!(chevron_glyph(Side::Left, false), right);
    assert_eq!(chevron_glyph(Side::Left, true), left);
    assert_eq!(chevron_glyph(Side::Right, false), left);
}

#[test]
fn a_secondary_dock_without_a_tray_keeps_only_the_clock_after_apps() {
    let make = || BarScene {
        clock: Some(("16:00".into(), "17/12/2026".into())),
        accent: Theme::default().accent, hover: None, search: true, apps: true, workspaces: Some((1, 2)), start: true, start_logo: StartLogo::Accent,
        mic: Some(Mic { muted: false, in_use: false }),
        lang: Some(crate::taskbar::lang::LangLabel { lang: "ZHO".into(), region: "CN".into() }),
        battery: Some((80, true)), net: Some(Net::Wired), net_rates: Some((1.0, 2.0)),
        sound: Some(Sound::of(0.5, false)), quick: true, tray: vec![None], chevron: Some(false),
        desktop: true, desktop_line: true,
        tasks: vec![TaskCell { icon: None, large: None, running: true, active: false, flashing: false, badge: None }],
    };
    let main = make().with_tray(true);
    let second = make().with_tray(false);
    assert!(main.mic.is_some() && main.quick && main.desktop && main.tray.len() == 1);
    assert_eq!(second.clock, main.clock);
    assert!(second.start && second.search && second.apps && second.workspaces == Some((1, 2)) && second.tasks.len() == 1);
    assert!(second.tray.is_empty() && second.chevron.is_none());
    assert!(second.mic.is_none() && second.lang.is_none() && second.battery.is_none());
    assert!(second.net.is_none() && second.net_rates.is_none() && second.sound.is_none());
    assert!(!second.quick && !second.desktop && !second.desktop_line);
}

#[test]
fn hits_find_the_part_under_the_pointer() {
    let parts = layout_dock(48.0, 1536.0, false, Contents { battery: true, clock: true, ..Contents::default() }, BUTTON_W);
    let hits = hits_of(&parts);
    assert_eq!(hit_at(&hits, parts.start.x + 1.0, 24.0), Some(BarHit::Start));
    assert_eq!(hit_at(&hits, parts.battery.unwrap().x + 1.0, 24.0), Some(BarHit::Battery));
    assert_eq!(parts.mic, None);
    let theme = Theme::default();
    let look = |muted, in_use| mic_look(Mic { muted, in_use }, MIC_TEST_ACCENT, &theme);
    assert_eq!((look(true, true), look(false, true)), ((GLYPH_MIC_OFF, MUTED), (GLYPH_MIC, MIC_TEST_ACCENT)));
    assert_eq!(look(false, false), (GLYPH_MIC, theme.text));
    assert_eq!(hit_at(&hits, parts.clock.unwrap().x + 1.0, 24.0), Some(BarHit::Clock));
    assert_eq!(hit_at(&hits, parts.divider.x + 1.0, 24.0), None);
    assert_eq!(hit_at(&hits, 1.0, 24.0), None);
    let parts = layout_dock(48.0, 1536.0, false, Contents { apps: true, workspaces: true, desktop: true, ..Contents::default() }, BUTTON_W);
    assert_eq!(hit_at(&hits_of(&parts), parts.apps.unwrap().x + 1.0, 24.0), Some(BarHit::Apps));
    assert_eq!(hit_at(&hits_of(&parts), parts.workspaces.unwrap().x + 1.0, 24.0), Some(BarHit::Workspaces));
    assert_eq!(hit_at(&hits_of(&parts), parts.desktop.unwrap().x + 1.0, 24.0), Some(BarHit::Desktop));
    assert_eq!(hit_at(&hits_of(&parts), parts.len - 0.5, 24.0), Some(BarHit::Desktop), "to the very end");
}

#[test]
fn a_cell_maps_to_screen_pixels_from_the_window_corner() {
    let win = RectI { left: 10, top: 447, right: 70, bottom: 633 };
    let cell = RectF { x: 0.0, y: 50.0, w: 48.0, h: 44.0 };
    assert_eq!(cell_on_screen(win, cell, 1.25), RectI { left: 10, top: 510, right: 70, bottom: 565 });
}

#[test]
fn a_dock_gone_down_stays_in_its_window_while_out() {
    let window = RectI { left: 700, top: 1010, right: 1220, bottom: 1070 };
    let rest = RectI { left: 760, top: 1016, right: 1160, bottom: 1070 };
    assert!(settles_in(window, rest, Place::Out), "no window move: no jump");
    assert!(!settles_in(rest, window, Place::Out), "bigger: the window must grow");
    assert!(!settles_in(window, rest, Place::Tucked) && !settles_in(window, rest, Place::Gone));
    assert_eq!(region_in(rest, window), RectI { left: 60, top: 6, right: 460, bottom: 60 });
}

#[test]
fn growing_and_shrinking_tell_apart() {
    let big = RectI { left: 700, top: 1010, right: 1220, bottom: 1070 };
    let small = RectI { left: 760, top: 1010, right: 1160, bottom: 1070 };
    assert!(contains(big, small) && !contains(small, big) && contains(big, big));
    assert_eq!(offset_in(small, big), Vector2 { x: 60.0, y: 0.0 });
}
