//! Tests for peek click matching and aim-triangle hysteresis.

use super::*;

#[test]
fn only_a_complete_click_on_the_same_card_can_close_it() {
    let x = PeekHit::Close(1);
    let image = PeekHit::Open(1);
    assert_eq!(click_action(Some((x, false)), Some(x), false), Some((1, true)));
    assert_eq!(click_action(Some((image, true)), Some(image), true), Some((1, true)));
    assert_eq!(click_action(Some((image, false)), Some(image), false), Some((1, false)));
    assert_eq!(click_action(Some((image, false)), Some(x), false), None);
    assert_eq!(click_action(Some((x, false)), Some(PeekHit::Close(0)), false), None);
    assert_eq!(click_action(None, Some(x), false), None);
}

#[test]
#[ignore = "creates one hidden test window"]
fn close_at_150_percent_reaches_only_the_test_window() {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, IsWindow, MSG, PM_REMOVE,
        PeekMessageW, SC_CLOSE, WM_SYSCOMMAND, WS_EX_NOACTIVATE, WS_POPUP,
    };
    use windows::core::w;
    // Hidden, owned by this test thread. Never send input to the desktop.
    let (cards, _) = peek::cards(1, false);
    let hit = peek::hit(&cards, 309.0 / 1.5, 30.0 / 1.5);
    assert_eq!(click_action(hit.map(|h| (h, false)), hit, false), Some((0, true)));
    unsafe {
        let hwnd = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 8, 8, None, None, None, None).unwrap();
        winwatch::request_close(hwnd.0 as isize).unwrap();
        let mut m = MSG::default();
        assert!(PeekMessageW(&mut m, Some(hwnd), WM_SYSCOMMAND, WM_SYSCOMMAND, PM_REMOVE).as_bool());
        assert_eq!(m.wParam.0, SC_CLOSE as usize);
        DispatchMessageW(&m);
        let open = IsWindow(Some(hwnd)).as_bool();
        if open {
            let _ = DestroyWindow(hwnd);
        }
        assert!(!open);
    }
}

/// Previews above a bottom dock: from x 400 to 800, their bottom at y 900.
const ABOVE: RectI = RectI { left: 400, top: 600, right: 800, bottom: 900 };

#[test]
fn moving_up_and_across_towards_the_previews_is_aiming_at_them() {
    // From the button at (450, 1000), up and to the right.
    assert!(aims_at((450, 1000), (480, 980), ABOVE, Side::Bottom));
    // Straight along the dock to the next button is not.
    assert!(!aims_at((450, 1000), (500, 1000), ABOVE, Side::Bottom));
    // Down, away from them, is not.
    assert!(!aims_at((450, 1000), (460, 1010), ABOVE, Side::Bottom));
    // Not moving at all is not.
    assert!(!aims_at((450, 1000), (450, 1000), ABOVE, Side::Bottom));
}

#[test]
fn on_a_side_dock_the_previews_are_aimed_at_sideways() {
    // Previews right of a left dock: their left edge at x 100.
    let right = RectI { left: 100, top: 300, right: 400, bottom: 700 };
    assert!(aims_at((30, 350), (50, 380), right, Side::Left));
    assert!(!aims_at((30, 350), (30, 400), right, Side::Left));
}
