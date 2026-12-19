use std::time::Instant;

use super::apply::until;
use super::devices::{battery_after, list_error_shown, read_again};
use super::*;
use crate::controls::wifi::LOCATION_OFF;

/// How long Windows pretends to take for the Bluetooth list.
pub static SLOW_LIST_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[test]
fn a_battery_search_that_finds_nothing_keeps_the_last_reading() {
    let buds = Some(("aa".to_string(), Some(80)));
    assert_eq!(battery_after(buds.clone(), "aa".into(), None), Some(("aa".into(), Some(80))));
    assert_eq!(battery_after(buds.clone(), "aa".into(), Some(75)), Some(("aa".into(), Some(75))));
    // Another device starts afresh.
    assert_eq!(battery_after(buds, "bb".into(), None), Some(("bb".into(), None)));
}

#[test]
fn a_wifi_list_that_fails_at_first_is_asked_again() {
    let mut calls = 0;
    let got = read_again(
        || {
            calls += 1;
            if calls < 3 { Err("not yet".to_string()) } else { Ok(7) }
        },
        5,
        Duration::ZERO,
    );
    assert_eq!((got, calls), (Ok(7), 3));
}

#[test]
fn a_wifi_list_gives_up_after_its_tries_or_at_once_when_location_is_off() {
    let mut calls = 0;
    let got: Result<u8, String> = read_again(
        || {
            calls += 1;
            Err("no".to_string())
        },
        4,
        Duration::ZERO,
    );
    assert_eq!((got, calls), (Err("no".to_string()), 4));
    let mut calls = 0;
    let got: Result<u8, String> = read_again(
        || {
            calls += 1;
            Err(LOCATION_OFF.to_string())
        },
        4,
        Duration::ZERO,
    );
    assert_eq!((got, calls), (Err(LOCATION_OFF.to_string()), 1));
}

#[test]
fn no_list_error_shows_while_wifi_is_off() {
    let e = Some("Windows couldn't list Wi-Fi networks".to_string());
    assert_eq!(list_error_shown(e.clone(), Some(false)), None);
    assert_eq!(list_error_shown(e.clone(), Some(true)), e);
    assert_eq!(list_error_shown(e.clone(), None), e);
}

/// The Bluetooth page as the island opens it, all of the service
/// running. Counts only.
#[test]
#[ignore = "reads this PC's devices and switches"]
fn live_the_bluetooth_page_fills() {
    let (tx, rx) = EventSender::new(windows::Win32::Foundation::HWND::default());
    let s = Service::start(tx);
    let t = Instant::now();
    s.act(ControlAction::Detail(Some(DetailKind::Bluetooth)));
    while t.elapsed() < Duration::from_secs(12) {
        if let Ok(AppEvent::Controls(c)) = rx.recv_timeout(Duration::from_millis(500)) {
            println!("{} ms: ready {}, slow {}, devices {}", t.elapsed().as_millis(), c.list_ready, c.list_slow, c.bt_devices.len());
            if c.list_ready {
                break;
            }
        }
    }
}

/// Back and into the page again: the list it had shows at once, while
/// Windows is asked again (that can take 30 s after Bluetooth is turned
/// on). Counts only.
#[test]
#[ignore = "reads this PC's devices and switches"]
fn live_the_bluetooth_page_opened_again_shows_its_list_at_once() {
    SLOW_LIST_MS.store(1500, std::sync::atomic::Ordering::Relaxed);
    let (tx, rx) = EventSender::new(windows::Win32::Foundation::HWND::default());
    let s = Service::start(tx);
    let next = || loop {
        if let Ok(AppEvent::Controls(c)) = rx.recv_timeout(Duration::from_secs(5)) {
            return c;
        }
    };
    let _ = next();
    s.act(ControlAction::Detail(Some(DetailKind::Bluetooth)));
    let first = loop {
        let c = next();
        if c.list_ready {
            break c.bt_devices.len();
        }
    };
    s.act(ControlAction::Detail(None));
    let _ = next();
    s.act(ControlAction::Detail(Some(DetailKind::Bluetooth)));
    let again = next();
    println!("first: {first}, opened again: ready {}, devices {}", again.list_ready, again.bt_devices.len());
    assert!(again.list_ready && again.bt_devices.len() == first);
}

#[test]
fn a_fast_drag_applies_only_the_last_value() {
    let got = coalesce(vec![
        ControlAction::Volume(0.1),
        ControlAction::MicMute(true),
        ControlAction::Volume(0.4),
        ControlAction::Brightness(0.2),
        ControlAction::Brightness(0.9),
    ]);
    assert_eq!(got, [ControlAction::MicMute(true), ControlAction::Volume(0.4), ControlAction::Brightness(0.9)]);
}

#[test]
fn fast_clicks_apply_only_the_last_one_but_every_shortcut_is_pressed() {
    use ControlAction as A;
    let got = coalesce(vec![A::Wifi(true), A::Airplane(true), A::Wifi(true), A::Wifi(false), A::Wifi(true)]);
    assert_eq!(got, [A::Wifi(true), A::Airplane(true), A::Wifi(true)]);
    // Narrator's shortcut turns it over, whatever it was.
    let twice = vec![A::Access(AccessItem::Narrator, true), A::Access(AccessItem::Narrator, false)];
    assert_eq!(coalesce(twice.clone()), twice);
}

#[test]
fn a_state_from_before_the_last_click_is_old() {
    let (cmd, _rx) = channel();
    let s = Service { cmd, sent: Cell::new(0) };
    let state = |answered| ControlsState { answered, ..Default::default() };
    assert!(!s.is_old(&state(0)));
    s.act(ControlAction::NightLight(true));
    s.act(ControlAction::NightLight(false));
    assert!(s.is_old(&state(1)));
    assert!(!s.is_old(&state(2)));
}

#[test]
fn a_switch_is_waited_for() {
    let asked = Cell::new(0);
    let slow = || {
        asked.set(asked.get() + 1);
        Some(asked.get() < 3)
    };
    assert_eq!(until("Bluetooth", false, slow), Ok(()));
    assert_eq!(asked.get(), 3);
}

#[test]
fn only_the_newest_level_of_each_app_goes_out() {
    let a = |k: &str, v: f32| ControlAction::AppVolume(k.into(), v);
    assert_eq!(coalesce(vec![a("x", 0.1), a("y", 0.2), a("x", 0.3)]), vec![a("y", 0.2), a("x", 0.3)]);
}

#[test]
fn app_mute_coalesces_per_app_without_dropping_other_apps() {
    let m = |k: &str, on: bool| ControlAction::AppMute(k.into(), on);
    assert_eq!(coalesce(vec![m("app_a", true), m("app_b", true), m("app_a", false)]), vec![m("app_b", true), m("app_a", false)]);
}
