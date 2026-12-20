//! Unit tests covering island geometry, input decoding, popups, tabs, and live media rendering helpers.

use crate::config::{Backdrop, BatteryOpens, Config, IslandCfg, Rgba, Theme};
use crate::layout::{RectF, RectI, SizeClass};
use crate::panels::{Live, PanelId};
use crate::popups::PopupKind;
use crate::presence::Presence;

use super::config_sync::{panel_ids, tray_visible};
use super::constants::{IDLE_GAP, IDLE_MIN_SCALE, IDLE_PAD, STRIP_BADGE_H};
use super::keyboard::{ime_steps, joined};
use super::popups_flow::{app_of_popup, tab_on_open};
use super::presence_loop::{allows_island_action, held_open, polls};
use super::render_sync::{
    LiveMiddle, closed_lyric_delay, draw_idle, idle_fit, idle_fit_scaled, live_middle, live_subtitle,
    live_title_area, music_colour, needs_redraw, slim_glow, solid_closed, solid_of, strip_badge_rect,
};
use super::tabs_flow::{ControlsAction, controls_action, first_tab};
use super::window_pos::{comes_to_front, island_region};

#[test]
fn only_the_closed_island_catches_clicks_inside_the_larger_window() {
    let frame = RectI { left: -1240, top: 50, right: -680, bottom: 318 };
    let pill = RectI { left: -1060, top: 58, right: -860, bottom: 92 };
    let region = island_region(pill, frame);
    assert_eq!(region, RectI { left: 180, top: 8, right: 380, bottom: 42 });
    assert!(region.contains(180, 8) && region.contains(379, 41));
    assert!(!region.contains(179, 8) && !region.contains(380, 8));
    assert!(!region.contains(180, 7) && !region.contains(180, 42));
}

#[test]
fn fullscreen_clock_suppresses_popups_expansion_controls_and_volume_keys() {
    assert!(allows_island_action(false, Presence::Normal));
    assert!(allows_island_action(false, Presence::Slim));
    assert!(!allows_island_action(false, Presence::Hidden));
    assert!(!allows_island_action(false, Presence::FullscreenClock));
    assert!(!allows_island_action(true, Presence::Normal));
    assert_eq!(controls_action(allows_island_action(false, Presence::FullscreenClock)), ControlsAction::WindowsQuickSettings);
}

#[test]
fn a_fullscreen_hidden_island_still_follows_the_cursor() {
    assert!(polls(true, false, Presence::Normal, false, 1));
    assert!(polls(false, false, Presence::Hidden, true, 2));
    assert!(!polls(false, true, Presence::Hidden, true, 2));
    assert!(!polls(false, true, Presence::Normal, true, 2));
    assert!(!polls(false, false, Presence::Hidden, false, 2));
    assert!(!polls(false, false, Presence::Hidden, true, 1));
}

#[test]
fn a_composition_is_retyped_only_where_it_changed() {
    assert_eq!(ime_steps("", "vie"), (0, "vie".into()));
    assert_eq!(ime_steps("vie", "viê"), (1, "ê".into()));
    assert_eq!(ime_steps("viê", "viêt"), (0, "t".into()));
    assert_eq!(ime_steps("viêt", "việt"), (2, "ệt".into()));
    assert_eq!(ime_steps("việt", ""), (4, String::new()));
    assert_eq!(ime_steps("abc", "abc"), (0, String::new()));
}

#[test]
fn the_unread_badge_is_a_small_pill_centred_on_its_line() {
    let one = strip_badge_rect(10.0, 17.0, 5.0);
    assert_eq!((one.w, one.h), (STRIP_BADGE_H, STRIP_BADGE_H));
    assert!((one.y + one.h / 2.0 - 17.0).abs() < 0.01);
    let two = strip_badge_rect(10.0, 17.0, 11.0);
    assert!(two.w > two.h, "\"9+\" is a pill");
    assert_eq!(two.x, 10.0);
}

#[test]
fn the_island_comes_to_the_front_when_it_opens_or_shows_a_popup() {
    assert!(comes_to_front(SizeClass::Expanded, false));
    assert!(comes_to_front(SizeClass::Popup, false));
    assert!(comes_to_front(SizeClass::Level, false));
    assert!(!comes_to_front(SizeClass::Collapsed, false), "closed, it stays put");
    assert!(!comes_to_front(SizeClass::Idle, false));
    assert!(!comes_to_front(SizeClass::Expanded, true), "never over a game holding the screen (#37)");
}

#[test]
fn the_middle_of_the_music_island_shows_the_title_the_clock_or_nothing() {
    assert_eq!(live_middle(SizeClass::Music, true), LiveMiddle::Title);
    assert_eq!(live_middle(SizeClass::Music, false), LiveMiddle::Title);
    assert_eq!(live_middle(SizeClass::Collapsed, true), LiveMiddle::Clock);
    assert_eq!(live_middle(SizeClass::Collapsed, false), LiveMiddle::Empty);
}

#[test]
fn the_clock_fits_between_the_cover_and_the_bars_of_the_closed_island() {
    let full = RectF { x: 0.0, y: 0.0, w: IslandCfg::default().collapsed_w, h: 34.0 };
    let mid = live_title_area(full);
    let (k, _) = idle_fit(mid.w, 40.0, 30.0, 0.0);
    assert!(k >= IDLE_MIN_SCALE, "the time stays readable");
}

#[test]
fn the_song_title_goes_between_the_cover_and_the_bars() {
    let full = RectF { x: 12.0, y: 0.0, w: 326.0, h: 34.0 };
    let t = live_title_area(full);
    assert!(t.x >= full.x + super::constants::LIVE_PAD + super::constants::LIVE_ART, "after the cover");
    assert!(t.x + t.w <= full.x + full.w - super::constants::LIVE_PAD - super::constants::LIVE_BARS_W, "before the bars");
    assert!(t.w > 200.0, "room for a title");
}

#[test]
fn closed_music_subtitle_prefers_lyric_and_falls_back_to_artist() {
    let mut live = Live {
        art: None,
        color: Rgba(0xFF, 0xFF, 0xFF, 0xFF),
        playing: true,
        title: "Song".into(),
        artist: "Artist".into(),
        lyric: Some("Current lyric line".into()),
        next_lyric_ms: Some(2_400),
    };
    assert_eq!(live_subtitle(&live), "Current lyric line");
    live.lyric = Some(String::new());
    assert_eq!(live_subtitle(&live), "Artist");
    live.lyric = None;
    assert_eq!(live_subtitle(&live), "Artist");
}

#[test]
fn closed_lyric_timer_only_arms_while_closed_visible_and_playing() {
    let live = Live {
        art: None,
        color: Rgba(0xFF, 0xFF, 0xFF, 0xFF),
        playing: true,
        title: "Song".into(),
        artist: "Artist".into(),
        lyric: Some("Line".into()),
        next_lyric_ms: Some(1_800),
    };
    assert_eq!(closed_lyric_delay(SizeClass::Music, false, Presence::Normal, Some(&live)), Some(1_800));
    assert_eq!(closed_lyric_delay(SizeClass::Expanded, false, Presence::Normal, Some(&live)), None);
    assert_eq!(closed_lyric_delay(SizeClass::Collapsed, false, Presence::Normal, Some(&live)), None);
    assert_eq!(closed_lyric_delay(SizeClass::Slim, false, Presence::Slim, Some(&live)), None);
    assert_eq!(closed_lyric_delay(SizeClass::Music, true, Presence::Normal, Some(&live)), None);
    assert_eq!(closed_lyric_delay(SizeClass::Music, false, Presence::Hidden, Some(&live)), None);
    let paused = Live { playing: false, ..live };
    assert_eq!(closed_lyric_delay(SizeClass::Music, false, Presence::Normal, Some(&paused)), None);
}

#[test]
fn a_long_clock_shrinks_to_fit_then_lets_the_day_go() {
    assert_eq!(idle_fit(150.0, 50.0, 40.0, 14.0), (1.0, true));
    let (k, day) = idle_fit(150.0, 70.0, 62.0, 14.0);
    assert!(day && k < 1.0 && k >= IDLE_MIN_SCALE);
    assert!((70.0 + IDLE_GAP + 62.0 + 14.0) * k <= 150.0 - 2.0 * IDLE_PAD + 0.01);
    assert_eq!(idle_fit(150.0, 70.0, 140.0, 14.0), (1.0, false));
    assert_eq!(idle_fit_scaled(222.0, 75.0, 60.0, 0.0, IDLE_GAP * 1.5, IDLE_PAD * 1.5), (1.0, true));
    assert_eq!(idle_fit_scaled(222.0, 90.0, 180.0, 14.0, IDLE_GAP * 1.5, IDLE_PAD * 1.5), (1.0, false));
}

#[test]
fn the_tray_icon_can_be_hidden_with_or_without_the_dock() {
    let mut cfg = Config::default();
    cfg.general.show_tray_icon = false;
    assert!(!tray_visible(&cfg));
    cfg.general.show_tray_icon = true;
    assert!(tray_visible(&cfg));
}

#[test]
fn the_thin_line_takes_the_music_colour_only_when_asked() {
    let song = Rgba(0xE0, 0xE0, 0xE0, 0xFF);
    assert_eq!(slim_glow(Some(song), true), Some(Rgba(0xE0, 0xE0, 0xE0, 0xCC)));
    assert_eq!(slim_glow(Some(song), false), None, "off: the line keeps the island's own colour");
    assert_eq!(slim_glow(None, true), None, "nothing playing");
}

fn notice(aumid: &str) -> PopupKind {
    PopupKind::Notification { app: "App".into(), title: "Hi".into(), aumid: aumid.into() }
}

#[test]
fn a_notification_showing_opens_the_island_on_its_tab() {
    let ids = [PanelId::Music, PanelId::Notifications];
    assert_eq!(tab_on_open(Some(&notice("a.b")), &ids, 0), 1);
    assert_eq!(tab_on_open(Some(&PopupKind::Error("x".into())), &ids, 0), 0, "other popups keep the tab");
    assert_eq!(tab_on_open(None, &ids, 0), 0);
    assert_eq!(tab_on_open(Some(&notice("a.b")), &[PanelId::Music], 0), 0, "no tab to show it in");
}

#[test]
fn a_click_on_a_notification_opens_the_app_it_came_from() {
    assert_eq!(app_of_popup(Some(&notice("com.squirrel.Discord.Discord"))), Some("com.squirrel.Discord.Discord"));
    assert_eq!(app_of_popup(Some(&notice(""))), None, "nothing known to open");
    assert_eq!(app_of_popup(Some(&PopupKind::Error("x".into()))), None);
    assert_eq!(app_of_popup(None), None);
}

#[test]
fn windows_quick_settings_on_the_battery_takes_the_controls_tab_off_the_island() {
    let mut cfg = Config::default();
    cfg.taskbar.enabled = false;
    assert!(panel_ids(&cfg).contains(&PanelId::Controls));
    cfg.taskbar.battery = BatteryOpens::Windows;
    assert!(panel_ids(&cfg).contains(&PanelId::Controls));
    cfg.taskbar.enabled = true;
    let ids = panel_ids(&cfg);
    assert!(!ids.contains(&PanelId::Controls));
    assert_eq!(ids.len(), panel_ids(&Config::default()).len() - 1);
}

#[test]
fn a_solid_closed_island_hides_what_is_behind_but_the_open_one_stays_glass() {
    for size in [SizeClass::Slim, SizeClass::Idle, SizeClass::Collapsed] {
        assert!(solid_closed(true, size));
        assert!(!solid_closed(false, size));
    }
    assert!(!solid_closed(true, SizeClass::Expanded));
    let glass = Theme { tint: Rgba(0x20, 0x30, 0x40, 0x80), ..Theme::default() };
    let s = solid_of(glass.clone());
    assert_eq!((s.backdrop, s.tint), (Backdrop::Solid, Rgba(0x20, 0x30, 0x40, 0xFF)));
    assert_eq!(s.text, glass.text);
}

#[test]
fn the_music_colour_is_on_the_closed_island_only() {
    let c = Some(Rgba(250, 250, 250, 255));
    for size in [SizeClass::Slim, SizeClass::Idle, SizeClass::Collapsed, SizeClass::Level, SizeClass::Popup] {
        assert_eq!(music_colour(c, true, size), c, "{size:?}");
    }
    assert_eq!(music_colour(c, true, SizeClass::Expanded), None, "open, the text must stay easy to read");
    assert_eq!(music_colour(c, false, SizeClass::Collapsed), None, "not chosen");
    assert_eq!(music_colour(None, true, SizeClass::Collapsed), None);
}

#[test]
fn notch_opened_from_the_dock_waits_for_the_pointer() {
    assert!(held_open(Some(6_000), 1_000));
    assert!(!held_open(Some(6_000), 6_000));
    assert!(!held_open(None, 1_000));
}

#[test]
fn the_calendar_stands_in_for_silent_music_only() {
    let (m, c) = (Some(0), Some(1));
    assert_eq!(first_tab(0, m, c, false, false), (1, true));
    assert_eq!(first_tab(1, m, c, true, true), (0, false));
    assert_eq!(first_tab(1, m, c, true, false), (1, false));
    assert_eq!(first_tab(4, m, c, false, false), (4, false));
    assert_eq!(first_tab(0, m, None, false, false), (0, false));
}

#[test]
fn battery_opens_the_notch_tab_or_windows_quick_settings() {
    assert_eq!(controls_action(true), ControlsAction::Notch);
    assert_eq!(controls_action(false), ControlsAction::WindowsQuickSettings);
}

#[test]
fn characters_that_come_in_two_are_put_together() {
    let mut half = None;
    assert_eq!(joined(&mut half, u16::from(b'a')), Some('a'));
    assert_eq!(joined(&mut half, 0xD83D), None);
    assert_eq!(joined(&mut half, 0xDC4D), Some('👍'));
    assert_eq!(joined(&mut half, 0xD83D), None);
    assert_eq!(joined(&mut half, u16::from(b'b')), Some('b'));
    assert_eq!(joined(&mut half, 0xDC4D), None);
}

#[test]
fn slim_line_redraws_when_the_music_colour_changes() {
    let (a, b) = (Some(Rgba(1, 2, 3, 255)), Some(Rgba(9, 9, 9, 255)));
    assert!(needs_redraw(SizeClass::Slim, true, a, b));
    assert!(needs_redraw(SizeClass::Slim, true, None, a));
    assert!(!needs_redraw(SizeClass::Slim, true, a, a));
    assert!(needs_redraw(SizeClass::Collapsed, true, a, a));
    assert!(!needs_redraw(SizeClass::Expanded, false, a, b));
}

#[test]
fn fullscreen_clock_and_active_pills_raise_above_cover_unless_game_or_paused() {
    use super::window_pos::should_raise_island;
    assert!(should_raise_island(false, Presence::FullscreenClock, true, false));
    assert!(should_raise_island(false, Presence::Normal, false, false));
    assert!(!should_raise_island(false, Presence::Normal, true, false));
    assert!(!should_raise_island(false, Presence::Hidden, false, false));
    assert!(!should_raise_island(true, Presence::FullscreenClock, false, false));
    assert!(!should_raise_island(false, Presence::FullscreenClock, true, true));
}

#[test]
#[ignore = "a picture for the README"]
fn picture_closed() {
    let theme = Theme::default();
    crate::ui::painter::shot::clear("closed", 160, 30, |p| draw_idle(p, RectF { x: 0.0, y: 0.0, w: 160.0, h: 30.0 }, &theme, None, None, 1.0));
}
