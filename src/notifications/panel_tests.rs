use std::collections::HashSet;

use super::actions::{Access, new_popups, unread_after, unread_badge};
use super::panel::NotifPanel;
use super::render::{Card, GAP, GROUP_H, ITEM_H, card_at, card_buttons, list_height};
use super::store::NotifItem;
use crate::layout::RectF;
use crate::panels::{Panel, PanelId};

fn n(id: u32, app: &str) -> NotifItem {
    NotifItem { id, aumid: String::new(), app: app.into(), title: "t".into(), body: String::new(), at_ms: id as i64, ..Default::default() }
}

#[test]
fn a_press_on_a_half_hidden_cards_buttons_is_not_a_swipe() {
    // The card's top is scrolled under the header; its buttons are where
    // the whole card puts them, not where its visible part starts.
    let whole = RectF { x: 0.0, y: 80.0, w: 400.0, h: 60.0 };
    let seen = RectF { y: 100.0, h: 40.0, ..whole };
    let cards = [Card { id: 7, whole, seen }];
    let [mute, close] = card_buttons(whole);
    assert!(close.y + close.h > seen.y, "the close button still shows");
    assert_eq!(card_at(&cards, close.x + 5.0, seen.y + 2.0), None);
    assert_eq!(card_at(&cards, mute.x + 5.0, seen.y + 2.0), None);
    assert_eq!(card_at(&cards, 50.0, 120.0).map(|c| c.id), Some(7));
    assert_eq!(card_at(&cards, 50.0, 85.0), None, "hidden under the header");
}

#[test]
fn new_notifications_add_up_until_the_tab_is_opened() {
    assert_eq!(unread_after(0, 2, false), 2);
    assert_eq!(unread_after(2, 1, false), 3);
    assert_eq!(unread_after(3, 4, true), 0, "seen while the tab is open");
}

#[test]
fn the_unread_badge_is_a_small_number() {
    // #73: a count instead of a big red dot.
    assert_eq!(unread_badge(0), None);
    assert_eq!(unread_badge(3).as_deref(), Some("3"));
    assert_eq!(unread_badge(9).as_deref(), Some("9"));
    assert_eq!(unread_badge(12).as_deref(), Some("9+"));
}

#[test]
fn nothing_pops_up_for_the_first_list() {
    let items = [n(1, "Mail")];
    assert!(new_popups(&HashSet::new(), &items, &[], false, &|_| true).is_empty());
}

#[test]
fn only_new_unmuted_items_pop_up() {
    let items = [n(1, "Mail"), n(2, "Mail"), n(3, "Spam")];
    let got = new_popups(&HashSet::from([1]), &items, &["spam".to_string()], true, &|_| true);
    assert_eq!(got.iter().map(|i| i.id).collect::<Vec<_>>(), [2]);
}

#[test]
fn apps_without_banners_in_windows_do_not_pop_up() {
    let items = [n(1, "Mail"), n(2, "Chat")];
    let got = new_popups(&HashSet::new(), &items, &[], true, &|i: &NotifItem| i.app != "Chat");
    assert_eq!(got.iter().map(|i| i.id).collect::<Vec<_>>(), [1]);
}

#[test]
fn list_height_counts_headers_and_rows() {
    let (a, b) = (n(1, "A"), n(2, "A"));
    let g = vec![("A".to_string(), vec![&a, &b])];
    assert_eq!(list_height(&g), GROUP_H + 2.0 * (ITEM_H + GAP));
}

#[test]
#[ignore = "a picture for the README"]
fn picture_notifications() {
    let (tx, _rx) = crate::events::EventSender::new(Default::default());
    let mut panel = NotifPanel::new(&tx);
    panel.access = Access::Allowed;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let item = |id, app: &str, title: &str, body: &str| NotifItem {
        title: title.into(),
        body: body.into(),
        at_ms: now - id as i64 * 240_000,
        ..n(id, app)
    };
    panel.store.items = vec![
        item(1, "Mail", "Your tickets for Saturday", "Two seats, row F. Doors open at 19:30."),
        item(2, "Mail", "Book club", "Shall we take the one about the lighthouse next?"),
        item(3, "Calendar", "Dentist", "Tomorrow at 10:15"),
    ];
    crate::ui::painter::shot::tab(PanelId::Notifications, |p, area, hits| panel.draw(p, area, hits));
}
