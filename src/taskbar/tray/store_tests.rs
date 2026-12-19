//! Tests for `TrayStore` state transitions and icon adoption.

use super::super::parse::{parse_tray, tests::nid};
use super::*;

#[test]
fn store_add_modify_delete_follow_windows_rules() {
    let mut s: TrayStore<u8> = TrayStore::default();
    let add = parse_tray(&nid(0, 956, 2 | 4, 1, 1, 0, 3, "a", 0, 0, 0, None)).unwrap();
    assert_eq!(s.apply(&add, Some(3), "x.exe"), (true, true));
    assert_eq!(s.apply(&add, Some(3), "x.exe").0, false);
    let modify_missing = parse_tray(&nid(1, 956, 4, 9, 9, 0, 0, "b", 0, 0, 0, None)).unwrap();
    assert_eq!(s.apply(&modify_missing, None, "x.exe").0, false);
    let del = parse_tray(&nid(2, 956, 0, 1, 1, 0, 0, "", 0, 0, 0, None)).unwrap();
    assert_eq!(s.apply(&del, None, "x.exe"), (true, true));
    assert!(s.icons().is_empty());
}

#[test]
fn fields_change_only_under_their_flags() {
    let mut s: TrayStore<u8> = TrayStore::default();
    let add = parse_tray(&nid(0, 956, 1 | 2 | 4, 1, 1, 0x401, 3, "first", 0, 0, 0, None)).unwrap();
    s.apply(&add, Some(3), "x.exe");
    let tip_only = parse_tray(&nid(1, 956, 4, 1, 1, 0x999, 8, "second", 0, 0, 0, None)).unwrap();
    assert_eq!(s.apply(&tip_only, Some(8), "y.exe"), (true, true));
    let t = &s.icons()[0];
    assert_eq!((t.tip.as_str(), t.callback, t.icon, t.exe.as_str()), ("second", 0x401, Some(3), "x.exe"));
}

#[test]
fn guid_icons_are_matched_by_guid_not_window() {
    let mut s: TrayStore<u8> = TrayStore::default();
    let add = parse_tray(&nid(0, 956, 4, 1, 1, 0, 0, "a", 0, 0, 0, Some(7))).unwrap();
    assert!(s.apply(&add, None, "x.exe").0);
    let modify = parse_tray(&nid(1, 956, 4, 2, 5, 0, 0, "b", 0, 0, 0, Some(7))).unwrap();
    assert!(s.apply(&modify, None, "x.exe").0);
    assert_eq!(s.icons().len(), 1);
    assert_eq!(s.icons()[0].tip, "b");
}

#[test]
fn hidden_state_and_version_are_kept() {
    let mut s: TrayStore<u8> = TrayStore::default();
    s.apply(&parse_tray(&nid(0, 956, 0, 1, 1, 0, 0, "", 0, 0, 0, None)).unwrap(), None, "x.exe");
    let hide = parse_tray(&nid(1, 956, 8, 1, 1, 0, 0, "", 1, 1, 0, None)).unwrap();
    s.apply(&hide, None, "x.exe");
    assert!(s.icons()[0].hidden);
    let v4 = parse_tray(&nid(4, 956, 0, 1, 1, 0, 0, "", 0, 0, 4, None)).unwrap();
    assert!(s.apply(&v4, None, "x.exe").0);
    assert_eq!(s.icons()[0].version, 4);
    let unmasked = parse_tray(&nid(1, 956, 8, 1, 1, 0, 0, "", 0, 0, 0, None)).unwrap();
    s.apply(&unmasked, None, "x.exe");
    assert!(s.icons()[0].hidden, "a state change outside the mask leaves it hidden");
}

#[test]
fn an_adopted_icon_follows_its_app_from_then_on() {
    let held = TrayIcon { id: TrayId::Window(1, 1), hwnd: 1, uid: 1, callback: 0xB00, icon: Some(1), tip: "old".into(), hidden: false, version: 3, exe: "x.exe".into() };
    let mut s: TrayStore<u8> = TrayStore::default();
    assert!(s.adopt(held.clone()));
    assert!(!s.adopt(held.clone()), "only once");
    // Its app may still add it: accepted, and brought up to date.
    let add = parse_tray(&nid(0, 956, 1 | 2 | 4, 1, 1, 0x401, 3, "new", 0, 0, 0, None)).unwrap();
    assert_eq!(s.apply(&add, Some(3), "x.exe"), (true, true));
    assert_eq!((s.icons().len(), s.icons()[0].callback, s.icons()[0].tip.as_str()), (1, 0x401, "new"));
    assert_eq!(s.icons()[0].version, 0, "an added icon starts with the plain messages");
    // Now it is an ordinary icon: a second add is refused.
    assert_eq!(s.apply(&add, Some(3), "x.exe"), (false, false));
}

#[test]
fn an_adopted_icon_is_silent_until_its_app_says_where_clicks_go() {
    let held = |uid, callback| TrayIcon { id: TrayId::Window(uid, 1), hwnd: uid, uid: 1, callback, icon: Some(1), tip: String::new(), hidden: false, version: 0, exe: "x.exe".into() };
    let mut s: TrayStore<u8> = TrayStore::default();
    s.adopt(held(1, 0));
    s.adopt(held(2, 0xB00));
    // An app may want no clicks at all: that one isn't silent.
    s.apply(&parse_tray(&nid(0, 956, 4, 3, 1, 0, 0, "c", 0, 0, 0, None)).unwrap(), None, "y.exe");
    assert_eq!(s.silent(), vec![TrayId::Window(1, 1)]);
    s.apply(&parse_tray(&nid(1, 956, 4, 1, 1, 0, 0, "tip", 0, 0, 0, None)).unwrap(), None, "x.exe");
    assert_eq!(s.silent().len(), 1, "a new tip alone doesn't help");
    s.apply(&parse_tray(&nid(0, 956, 1, 1, 1, 0x401, 0, "", 0, 0, 0, None)).unwrap(), None, "x.exe");
    assert!(s.silent().is_empty());
}

#[test]
fn an_adopted_icon_windows_let_go_of_is_dropped_unless_its_app_added_it() {
    let held = |hwnd| TrayIcon { id: TrayId::Window(hwnd, 1), hwnd, uid: 1, callback: 0, icon: Some(1), tip: String::new(), hidden: false, version: 0, exe: "x.exe".into() };
    let mut s: TrayStore<u8> = TrayStore::default();
    s.adopt(held(1));
    s.adopt(held(2));
    // The app of the second adds it itself meanwhile: it's its own now.
    s.apply(&parse_tray(&nid(0, 956, 1, 2, 1, 0x401, 0, "", 0, 0, 0, None)).unwrap(), None, "x.exe");
    assert_eq!(s.adopted(), vec![(TrayId::Window(1, 1), 1, 1)]);
    // Windows let go of both: only the adopted one goes.
    assert!(s.drop_adopted(&[TrayId::Window(1, 1), TrayId::Window(2, 1)]));
    assert_eq!(s.icons().iter().map(|t| t.hwnd).collect::<Vec<_>>(), [2]);
    assert!(s.adopted().is_empty());
    assert!(!s.drop_adopted(&[TrayId::Window(1, 1)]), "nothing more to drop");
}

#[test]
fn setfocus_is_accepted_without_change_and_windows_can_be_dropped() {
    let mut s: TrayStore<u8> = TrayStore::default();
    s.apply(&parse_tray(&nid(0, 956, 0, 1, 1, 0, 0, "", 0, 0, 0, None)).unwrap(), None, "x.exe");
    s.apply(&parse_tray(&nid(0, 956, 0, 2, 1, 0, 0, "", 0, 0, 0, None)).unwrap(), None, "y.exe");
    assert_eq!(s.apply(&parse_tray(&nid(3, 956, 0, 1, 1, 0, 0, "", 0, 0, 0, None)).unwrap(), None, "x.exe"), (true, false));
    assert!(s.remove_window(1));
    assert!(!s.remove_window(1));
    assert_eq!(s.icons().len(), 1);
}

#[test]
fn icons_of_windows_that_are_gone_are_dropped() {
    let mut s: TrayStore<u8> = TrayStore::default();
    s.apply(&parse_tray(&nid(0, 956, 0, 1, 1, 0, 0, "", 0, 0, 0, None)).unwrap(), None, "x.exe");
    s.apply(&parse_tray(&nid(0, 956, 0, 2, 1, 0, 0, "", 0, 0, 0, None)).unwrap(), None, "y.exe");
    assert!(s.remove_dead(|h| h != 2));
    assert_eq!(s.icons().iter().map(|t| t.hwnd).collect::<Vec<_>>(), [1]);
    assert!(!s.remove_dead(|h| h != 2), "nothing more to drop");
}
