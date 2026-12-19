//! Tests for taskbar tray visibility, microphone suppression, sound tooltips, and menu waits.

use super::interact::sound_words;
use super::*;

#[test]
fn the_speaker_tip_says_the_level_or_muted() {
    assert_eq!(sound_words(Some((0.45, false))), "Volume 45%");
    assert_eq!(sound_words(Some((0.45, true))), "Muted");
    assert_eq!(sound_words(None), "Sound");
}

#[test]
fn windows_mic_icon_is_hidden_when_the_dock_mic_is_off() {
    // Off in Settings: no mic of any kind on the dock.
    assert!(hides_windows_mic(false, false));
    // On, with its own button: that button says it.
    assert!(hides_windows_mic(true, true));
    // On, but this PC has no mic button: Windows' sign stays.
    assert!(!hides_windows_mic(true, false));
}

#[test]
fn the_flyout_stays_while_an_icons_menu_comes_and_is_open() {
    assert!(waits_for_menu(50, || false), "the menu is on its way");
    assert!(waits_for_menu(60_000, || true), "as long as it is open");
    assert!(!waits_for_menu(MENU_COMES_MS, || false), "none came, or it has gone");
}

#[test]
fn tray_shows_only_on_main_screen_or_on_every_screen() {
    assert!(bar_shows_tray(BarMonitors::Primary, Some(0), 0));
    assert!(!bar_shows_tray(BarMonitors::Primary, Some(0), 1));
    assert!(bar_shows_tray(BarMonitors::Primary, Some(1), 1));
    assert!(!bar_shows_tray(BarMonitors::Primary, Some(1), 0));
    assert!(!bar_shows_tray(BarMonitors::Primary, None, 0));
    assert!(bar_shows_tray(BarMonitors::All, Some(0), 0));
    assert!(bar_shows_tray(BarMonitors::All, Some(0), 1));
    assert!(bar_shows_tray(BarMonitors::All, Some(1), 0));
}
