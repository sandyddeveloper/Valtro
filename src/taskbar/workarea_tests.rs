//! Tests for work area reclamation, settled bounds, and change rate-limiting.

use super::*;

const SCREEN: RectI = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
const LEFT: RectI = RectI { left: 0, top: 0, right: 60, bottom: 1080 };
const BOTTOM: RectI = RectI { left: 0, top: 1020, right: 1920, bottom: 1080 };

#[test]
fn space_our_app_bar_holds_is_never_freed() {
    // Windows' hidden bar held the same bottom strip our dock holds now.
    let work = RectI { bottom: 1020, ..SCREEN };
    assert_eq!(settled_keeping(work, SCREEN, &[BOTTOM], &[], &[BOTTOM]), work);
    // Another strip of Windows' is freed as ever.
    let both = RectI { left: 60, bottom: 1020, ..SCREEN };
    assert_eq!(settled_keeping(both, SCREEN, &[LEFT], &[], &[BOTTOM]), work);
}

#[test]
fn a_hidden_taskbar_gives_its_strip_to_maximised_windows() {
    assert_eq!(settled(RectI { left: 60, ..SCREEN }, SCREEN, &[LEFT], &[]), SCREEN);
    assert_eq!(settled(RectI { bottom: 1020, ..SCREEN }, SCREEN, &[BOTTOM], &[]), SCREEN);
    // Already free: nothing to do.
    assert_eq!(settled(SCREEN, SCREEN, &[LEFT], &[]), SCREEN);
}

#[test]
fn a_dock_that_stays_keeps_only_its_own_strip() {
    let dock = RectI { right: 45, ..LEFT };
    let held = RectI { left: 45, ..SCREEN };
    assert_eq!(settled(RectI { left: 60, ..SCREEN }, SCREEN, &[LEFT], &[dock]), held);
    assert_eq!(settled(held, SCREEN, &[LEFT, dock], &[dock]), held);
    // It starts hiding: the strip goes to the windows.
    assert_eq!(settled(held, SCREEN, &[LEFT, dock], &[]), SCREEN);
    // Ours at the bottom, Windows' on the left: only the left is freed.
    let bottom = RectI { top: 1035, ..SCREEN };
    assert_eq!(settled(RectI { left: 60, ..SCREEN }, SCREEN, &[LEFT], &[bottom]), RectI { bottom: 1035, ..SCREEN });
}

#[test]
fn another_apps_bar_keeps_its_space() {
    // Something else holds 100 px there, past Windows' own bar.
    let work = RectI { left: 160, ..SCREEN };
    assert_eq!(settled(work, SCREEN, &[LEFT], &[]), work);
    // A bar that slid off the screen (real auto-hide) holds nothing, and
    // one on another screen nothing here.
    assert_eq!(settled(SCREEN, SCREEN, &[], &[RectI { left: -58, right: 2, ..LEFT }]), SCREEN);
    assert_eq!(settled(SCREEN, SCREEN, &[], &[RectI { left: 1920, right: 1980, ..LEFT }]), SCREEN);
}

#[test]
fn windows_taskbar_gets_its_strip_back_and_only_once() {
    let dock = RectI { right: 45, ..LEFT };
    let work = RectI { left: 60, ..SCREEN };
    assert_eq!(settled(SCREEN, SCREEN, &[], &[LEFT]), work);
    assert_eq!(settled(RectI { left: 45, ..SCREEN }, SCREEN, &[dock], &[LEFT]), work);
    assert_eq!(settled(work, SCREEN, &[dock], &[LEFT]), work);
}

#[test]
fn maximised_and_snapped_windows_follow_the_work_area() {
    let old = RectI { left: 60, ..SCREEN };
    // Maximised: its frame hangs 9 px over each side.
    let max = RectI { left: 51, top: -9, right: 1929, bottom: 1089 };
    assert_eq!(followed(max, old, SCREEN), Some(RectI { left: -9, ..max }));
    // Snapped left grows; snapped right stays.
    let left = RectI { left: 53, top: 0, right: 990, bottom: 1087 };
    assert_eq!(followed(left, old, SCREEN), Some(RectI { left: -7, ..left }));
    assert_eq!(followed(RectI { left: 990, ..max }, old, SCREEN), None);
}

#[test]
fn it_stops_arguing_with_windows_and_tries_again_later() {
    let mut g = Guard::default();
    assert_eq!((0..8).filter(|i| g.pass(20_000 + i)).count(), 6);
    assert!(g.pass(20_000 + GUARD_MS));
}

#[test]
fn a_change_held_back_is_tried_again_once_the_guard_opens() {
    let mut g = Guard::default();
    (0..6).for_each(|i| assert!(g.pass(20_000 + i)));
    assert!(!g.pass(20_100));
    let wait = g.opens_in(20_100);
    assert_eq!(wait, GUARD_MS - 100);
    assert!(g.pass(20_100 + wait));
}
