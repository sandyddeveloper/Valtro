//! Tests for menu proximity checks and dock full-width rules.

use super::*;

const SCREEN: RectI = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
const DOCK: RectI = RectI { left: 600, top: 1020, right: 1320, bottom: 1072 };

#[test]
fn a_menu_opened_from_the_dock_keeps_it_out() {
    // A tray icon's menu, opened upward from where the pointer was.
    let menu = RectI { left: 1100, top: 760, right: 1340, bottom: 1040 };
    assert!(touches(DOCK, menu));
    // Just above it, as menus that open at the dock's edge are.
    assert!(touches(DOCK, RectI { top: 800, bottom: 1016, ..menu }));
    // A menu somewhere else on the screen is not the dock's.
    assert!(!touches(DOCK, RectI { left: 100, top: 100, right: 300, bottom: 400 }));
    assert!(!touches(DOCK, RectI { top: 700, bottom: 1000, ..menu }));
}

#[test]
fn only_something_menu_sized_counts_as_a_menu() {
    assert!(menu_sized(RectI { left: 1100, top: 760, right: 1340, bottom: 1040 }, SCREEN));
    // A borderless game or a video over the whole screen is no menu.
    assert!(!menu_sized(SCREEN, SCREEN));
    assert!(!menu_sized(RectI { left: 0, top: 500, right: 1920, bottom: 1080 }, SCREEN));
}

#[test]
fn the_dock_goes_full_width_as_its_setting_says() {
    use crate::config::BarWidth;
    assert!(!wants_full(BarWidth::Fit, true));
    assert!(wants_full(BarWidth::Full, false));
    assert!(wants_full(BarWidth::Maximized, true));
    assert!(!wants_full(BarWidth::Maximized, false));
}

#[test]
fn overlaps_cover_ignores_tiny_helpers_and_requires_intersection() {
    let right_dock = RectI { left: 1462, top: 110, right: 1528, bottom: 743 };
    assert!(overlaps_cover(right_dock, RectI { left: -7, top: -7, right: 1543, bottom: 871 }));
    assert!(!overlaps_cover(right_dock, RectI { left: 0, top: 0, right: 1, bottom: 1 }));
    assert!(!overlaps_cover(RectI { left: 0, top: 0, right: 64, bottom: 600 }, RectI { left: 0, top: 0, right: 1, bottom: 1 }));
    assert!(!overlaps_cover(right_dock, RectI { left: 100, top: 100, right: 1462, bottom: 700 }));
}

#[test]
fn protected_overlays_keep_system_panels_and_menus_above_dock() {
    assert!(is_protected_overlay("#32768", None, false));
    assert!(is_protected_overlay("tooltips_class32", None, false));
    assert!(is_protected_overlay("XamlExplorerHostIslandWindow_WASDK", None, false));
    assert!(is_protected_overlay("Progman", None, false));
    assert!(is_protected_overlay("Windows.UI.Core.CoreWindow", Some("StartMenuExperienceHost.exe"), false));
    assert!(is_protected_overlay("Windows.UI.Core.CoreWindow", Some("SearchHost.exe"), false));
    assert!(is_protected_overlay("Chrome_WidgetWin_1", None, true));
    assert!(!is_protected_overlay("Chrome_WidgetWin_1", None, false));
    assert!(!is_protected_overlay("CASCADIA_HOSTING_WINDOW_CLASS", None, false));
}
