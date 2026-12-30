//! Unit tests for foreground/fullscreen/maximized/snapped window state detection.

use super::*;

const SCREEN: RectI = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };

fn app(rect: RectI, zoomed: bool) -> AppWindow {
    AppWindow { rect, class: "App".into(), zoomed, framed: true, topmost: false, snapped: false }
}

fn snapped(rect: RectI) -> AppWindow {
    AppWindow { snapped: true, ..app(rect, false) }
}

#[test]
fn windows_snapped_side_by_side_under_the_island_count_as_maximised() {
    let left = snapped(RectI { left: -7, top: 0, right: 967, bottom: 1087 });
    let right = snapped(RectI { left: 953, top: 0, right: 1927, bottom: 1087 });
    assert_eq!(screen_state(&[left.clone(), right.clone()], SCREEN), (false, true));
    assert_eq!(screen_state(&[right], SCREEN), (false, true));
    assert_eq!(screen_state(&[left], SCREEN), (false, true));
}

#[test]
fn a_snapped_window_away_from_the_island_does_not() {
    let bottom = snapped(RectI { left: -7, top: 540, right: 967, bottom: 1087 });
    let third = snapped(RectI { left: -7, top: 0, right: 640, bottom: 1087 });
    assert_eq!(screen_state(&[bottom], SCREEN), (false, false));
    assert_eq!(screen_state(&[third], SCREEN), (false, false));
    let placed = app(RectI { left: 500, top: 0, right: 1400, bottom: 900 }, false);
    assert_eq!(screen_state(&[placed], SCREEN), (false, false));
}

#[test]
fn a_small_window_in_front_does_not_uncover_a_maximised_one() {
    let max = app(RectI { left: -8, top: -8, right: 1928, bottom: 1088 }, true);
    let small = app(RectI { left: 400, top: 200, right: 900, bottom: 600 }, false);
    assert_eq!(screen_state(&[max.clone()], SCREEN), (false, true));
    assert_eq!(screen_state(&[small.clone(), max], SCREEN), (false, true));
    assert_eq!(screen_state(&[small], SCREEN), (false, false));
    assert_eq!(screen_state(&[], SCREEN), (false, false));
}

#[test]
fn only_the_app_in_front_is_fullscreen() {
    let full = app(SCREEN, false);
    let small = app(RectI { left: 400, top: 200, right: 900, bottom: 600 }, false);
    assert_eq!(screen_state(&[full.clone(), small.clone()], SCREEN), (true, true));
    assert_eq!(screen_state(&[small, full], SCREEN), (false, true));
}

#[test]
fn a_frameless_maximised_window_covering_the_screen_is_fullscreen() {
    let video = AppWindow { framed: false, ..app(SCREEN, true) };
    assert_eq!(screen_state(&[video], SCREEN), (true, true));
}

#[test]
fn a_floating_window_does_not_end_fullscreen() {
    let pip = AppWindow { topmost: true, ..app(RectI { left: 1400, top: 700, right: 1900, bottom: 1000 }, false) };
    assert_eq!(screen_state(&[pip, app(SCREEN, false)], SCREEN), (true, true));
}

#[test]
fn nothing_behind_the_lifted_desktop_counts() {
    let desktop = AppWindow { class: "Progman".into(), ..app(SCREEN, false) };
    let full = app(SCREEN, false);
    assert_eq!(screen_state(&[desktop, full], SCREEN), (false, false));
}

#[test]
fn chromium_1px_inset_fullscreen_still_counts_as_fullscreen() {
    let brave = AppWindow { class: "Chrome_WidgetWin_1".into(), ..app(RectI { left: 0, top: 0, right: 1920, bottom: 1079 }, false) };
    assert_eq!(screen_state(&[brave], SCREEN), (true, true));
}
