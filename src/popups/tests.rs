//! Unit tests for popup content formatting and FIFO replacement queue behavior.

use super::*;
use crate::layout::RectF;

#[test]
fn volume_content_shows_percent_and_mute_glyph() {
    let c = popup_content(&PopupKind::Volume { level: 0.42, muted: false });
    assert_eq!((c.title.as_str(), c.detail.as_str(), c.level), ("Volume", "42%", Some(0.42)));
    let m = popup_content(&PopupKind::Volume { level: 0.42, muted: true });
    assert_eq!((m.glyph, m.detail.as_str()), ('\u{E74F}', "Muted"));
}

#[test]
fn a_device_or_network_that_goes_away_says_disconnected() {
    let b = popup_content(&PopupKind::BluetoothGone { name: "Buds".into() });
    assert_eq!((b.glyph, b.title.as_str(), b.detail.as_str()), ('\u{E702}', "Buds", "Disconnected"));
    let on = popup_content(&PopupKind::Wifi { name: "Home".into(), connected: true });
    assert_eq!((on.title.as_str(), on.detail.as_str()), ("Home", "Connected"));
    let off = popup_content(&PopupKind::Wifi { name: "Home".into(), connected: false });
    assert_eq!(off.detail, "Disconnected");
    for k in [PopupKind::BluetoothGone { name: "x".into() }, PopupKind::Wifi { name: "x".into(), connected: true }] {
        assert_eq!(k.size(), SizeClass::Popup);
    }
}

#[test]
fn bluetooth_content_shows_battery_when_known() {
    let c = popup_content(&PopupKind::Bluetooth { name: "Buds".into(), battery: Some(80) });
    assert_eq!((c.title.as_str(), c.detail.as_str(), c.level), ("Buds", "Connected · 80%", None));
    let n = popup_content(&PopupKind::Bluetooth { name: "Mouse".into(), battery: None });
    assert_eq!(n.detail, "Connected");
}

#[test]
fn caps_and_mic_content() {
    assert_eq!(popup_content(&PopupKind::Caps(true)).detail, "On");
    assert_eq!(popup_content(&PopupKind::Mic(true)).glyph, '\u{EC54}');
    assert_eq!(popup_content(&PopupKind::Brightness(70)).level, Some(0.7));
}

#[test]
fn same_kind_replaces_and_extends() {
    let mut q = PopupQueue::default();
    q.push(PopupKind::Volume { level: 0.2, muted: false }, 0, 1500);
    q.push(PopupKind::Volume { level: 0.4, muted: false }, 1000, 1500);
    assert_eq!(q.current(2400), Some(&PopupKind::Volume { level: 0.4, muted: false }));
    assert_eq!(q.current(2600), None);
}

#[test]
fn different_kind_queues_fifo() {
    let mut q = PopupQueue::default();
    q.push(PopupKind::Caps(true), 0, 1500);
    q.push(PopupKind::Mic(true), 100, 1500);
    assert_eq!(q.current(200), Some(&PopupKind::Caps(true)));
    assert_eq!(q.current(1600), Some(&PopupKind::Mic(true)));
    assert_eq!(q.current(3200), None);
}

#[test]
fn two_reminders_for_the_same_time_both_show() {
    let r = |what: &str| PopupKind::Reminder { what: what.into(), when: "Today, 18:00".into() };
    let mut q = PopupQueue::default();
    q.push(r("a"), 0, 1000);
    q.push(r("b"), 0, 1000);
    q.push(r("c"), 0, 1000);
    assert_eq!(q.current(REMINDER_MS - 1), Some(&r("a")));
    assert_eq!(q.current(REMINDER_MS + 1), Some(&r("b")));
    assert_eq!(q.current(2 * REMINDER_MS + 1), Some(&r("c")));
}

#[test]
fn opening_the_island_keeps_the_reminders_not_shown_yet() {
    let r = |what: &str| PopupKind::Reminder { what: what.into(), when: "Today, 18:00".into() };
    let mut q = PopupQueue::default();
    q.push(r("seen"), 0, 1000);
    q.push(PopupKind::Timer { minutes: 5 }, 0, 1000);
    q.push(r("next"), 0, 1000);
    assert_eq!(q.clear(), [r("next")]);
    assert_eq!(q.current(0), None);
}

#[test]
fn expired_popup_advances() {
    let mut q = PopupQueue::default();
    q.push(PopupKind::Brightness(50), 0, 1000);
    q.push(PopupKind::Caps(false), 0, 1000);
    assert_eq!(q.current(1001), Some(&PopupKind::Caps(false)));
    assert!(q.deadline().is_some());
}

#[test]
fn error_and_bluetooth_durations() {
    let mut q = PopupQueue::default();
    q.push(PopupKind::Error("bad".into()), 0, 1500);
    assert!(q.current(4999).is_some() && q.current(5001).is_none());
    let u = PopupKind::UpdateError("same".into());
    assert_eq!(popup_content(&u).title, "Update failed");
    q.push(u, 0, 1500);
    assert!(q.current(4999).is_some() && q.current(5001).is_none());
    let mut qb = PopupQueue::default();
    qb.push(PopupKind::Bluetooth { name: "Buds".into(), battery: Some(80) }, 0, 1500);
    assert!(qb.current(2999).is_some() && qb.current(3001).is_none());
}

#[test]
fn mobile_call_and_file_popups_route_clicks_accurately() {
    let r = RectF { x: 0.0, y: 0.0, w: 320.0, h: 60.0 };
    let call = PopupKind::MobileCall { caller: "Alex".into(), number: "+1555".into(), active: false, hfp_ready: true };
    let c = popup_content(&call);
    assert_eq!((c.title.as_str(), c.detail.as_str()), ("Alex", "Incoming · BT voice ready"));
    let (ans, dec) = call_buttons(r);
    assert_eq!(hit_popup(r, &call, ans.x + 4.0, ans.y + 4.0), Some(PopupClick::AnswerCall));
    assert_eq!(hit_popup(r, &call, dec.x + 4.0, dec.y + 4.0), Some(PopupClick::DeclineCall));
    assert_eq!(hit_popup(r, &call, 20.0, 20.0), Some(PopupClick::OpenPhone));

    let file = PopupKind::MobileFile { name: "photo.jpg".into(), path: "C:\\Downloads\\photo.jpg".into() };
    assert_eq!(hit_popup(r, &file, 10.0, 10.0), Some(PopupClick::OpenFile("C:\\Downloads\\photo.jpg".into())));
}

#[test]
fn same_kind_waiting_in_queue_is_updated_in_place() {
    let mut q = PopupQueue::default();
    q.push(PopupKind::Caps(true), 0, 1000);
    q.push(PopupKind::Volume { level: 0.1, muted: false }, 0, 1000);
    q.push(PopupKind::Volume { level: 0.9, muted: false }, 10, 1000);
    assert_eq!(q.current(1001), Some(&PopupKind::Volume { level: 0.9, muted: false }));
}

#[test]
fn distraction_shield_only_filters_interrupting_toast_popups() {
    assert!(PopupKind::Notification { app: "Mail".into(), title: "Hi".into(), aumid: "".into() }.is_distraction());
    assert!(PopupKind::MobileNotif { app: "Chat".into(), title: "Ping".into(), body: "".into() }.is_distraction());
    assert!(PopupKind::Wifi { name: "Home".into(), connected: true }.is_distraction());
    assert!(!PopupKind::Timer { minutes: 25 }.is_distraction());
    assert!(!PopupKind::Volume { level: 0.5, muted: false }.is_distraction());
    assert!(!PopupKind::Mic(true).is_distraction());
    assert!(!PopupKind::MobileCall { caller: "Alex".into(), number: "123".into(), active: false, hfp_ready: true }.is_distraction());
}

#[test]
fn timer_and_reminder_alarm_popups_route_turn_off_and_snooze() {
    let r = RectF { x: 0.0, y: 0.0, w: 380.0, h: 60.0 };
    let timer = PopupKind::Timer { minutes: 10 };
    let tb = timer_button(r);
    assert_eq!(hit_popup(r, &timer, tb.x + 6.0, tb.y + 6.0), Some(PopupClick::StopTimer));
    assert_eq!(hit_popup(r, &timer, 20.0, 20.0), Some(PopupClick::OpenWidgets));

    let rem = PopupKind::Reminder { what: "Stand up".into(), when: "Now".into() };
    let (snz, off) = reminder_buttons(r);
    assert_eq!(hit_popup(r, &rem, off.x + 6.0, off.y + 6.0), Some(PopupClick::DismissReminder("Stand up".into())));
    assert_eq!(hit_popup(r, &rem, snz.x + 6.0, snz.y + 6.0), Some(PopupClick::SnoozeReminder("Stand up".into())));
    assert_eq!(hit_popup(r, &rem, 20.0, 20.0), Some(PopupClick::OpenCalendar));

    let mut q = PopupQueue::default();
    q.push(timer.clone(), 0, 1000);
    q.push(rem.clone(), 0, 1000);
    q.remove_where(500, |k| matches!(k, PopupKind::Timer { .. }));
    assert_eq!(q.current(500), Some(&rem));
}
