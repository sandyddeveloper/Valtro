//! Tests for held-icon discovery, click probing, and backing removal.

use super::decode::{icon_resource, without_backing};
use super::*;

fn owner(hwnd: u32, image: &str) -> Owner {
    Owner { hwnd, pid: 1, image: image.into() }
}

fn setting(uid: Option<u32>, exe: &str) -> IconSetting {
    IconSetting { key: String::new(), guid: None, uid, exe: exe.into(), promoted: false }
}

#[test]
fn an_icon_belongs_to_a_window_of_its_program() {
    let wins = [owner(1, "Fan.EXE"), owner(2, "otherfan.exe"), owner(3, "fan.exe"), owner(4, "")];
    let hwnds = |s: &IconSetting| candidates(s, &wins).iter().map(|w| w.hwnd).collect::<Vec<_>>();
    assert_eq!(hwnds(&setting(Some(1), r"C:\Tools\fan.exe")), vec![1, 3]);
    assert!(hwnds(&setting(None, r"C:\Tools\fan.exe")).is_empty());
    assert!(hwnds(&setting(Some(1), "")).is_empty());
}

#[test]
fn a_picture_is_stored_bottom_up_with_a_mask() {
    let r = icon_resource(1, 2, &[1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!((r.len(), r[0], r[4], r[8], r[12], r[14]), (40 + 8 + 8, 40, 1, 4, 1, 32));
    assert_eq!(r[40..48], [5, 6, 7, 8, 1, 2, 3, 4]);
}

#[test]
fn a_saved_pictures_grey_backing_is_removed() {
    let grey = [30u8, 30, 29, 255];
    let mut px = grey.repeat(9);
    px[16..20].copy_from_slice(&[0, 255, 0, 255]);
    let out = without_backing(3, 3, px);
    assert_eq!(out[0..4], [0, 0, 0, 0]);
    assert_eq!(out[16..20], [0, 255, 0, 255]);
    // Clear corners, or a coloured tile: the picture is its own.
    let mut clear = grey.repeat(9);
    clear[3] = 0;
    assert_eq!(without_backing(3, 3, clear.clone()), clear);
    let tile = [200u8, 80, 20, 255].repeat(9);
    assert_eq!(without_backing(3, 3, tile.clone()), tile);
}

#[test]
fn the_one_message_let_in_is_the_icons() {
    assert_eq!(click_message(&mut |m| m == 0xB00), Some(0xB00));
    assert_eq!(click_message(&mut |_| false), None);
    // An app that takes anything: none can be told apart, and it isn't
    // flooded with guesses.
    let mut sent = 0;
    assert_eq!(click_message(&mut |_| { sent += 1; true }), None);
    assert_eq!(sent, 2);
}

/// Live check (run with --ignored): with the tray just started, what
/// Explorer holds and we don't is found. Counts only.
#[test]
#[ignore]
fn live_held_icons_are_found() {
    let explorer = crate::taskbar::explorer::explorer_main_tray().expect("taskbar");
    let icons = missing_icons(&super::super::settings::read_settings(), explorer, &[]);
    let n = |f: &dyn Fn(&Icon) -> bool| icons.iter().filter(|i| f(i)).count();
    println!("held {}, with picture {}, with tip {}, clickable {}", icons.len(), n(&|i| i.icon.is_some()), n(&|i| !i.tip.is_empty()), n(&|i| i.callback != 0));
    assert!(!icons.is_empty());
    assert!(icons.iter().all(|i| i.icon.is_some()));
}

/// Live check (run with --ignored): how many of Explorer's own icons
/// (Bluetooth's among them) it holds now. Counts only.
#[test]
#[ignore]
fn live_explorers_own_icons_held() {
    let explorer = crate::taskbar::explorer::explorer_main_tray().expect("taskbar");
    let settings = super::super::settings::read_settings();
    let own: Vec<_> = settings.iter().filter(|s| s.exe.to_ascii_lowercase().ends_with("\\explorer.exe") && s.uid.is_some()).collect();
    let windows = all_windows();
    let held: usize = own.iter().map(|s| candidates(s, &windows).iter().filter(|w| s.uid.is_some_and(|u| holds(explorer, w.hwnd, u))).count()).sum();
    println!("Explorer's own icons: known {}, held now {}", own.len(), held);
}
