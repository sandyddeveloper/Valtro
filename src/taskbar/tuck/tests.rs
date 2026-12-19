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
