//! Tests for status item ordering, network speed widths, sound, language, and desktop strip.

use super::*;
use crate::taskbar::bar::{BarHit, hit_at, hits_of};

const ENDS: Contents = Contents { battery: true, clock: true, ..Contents::EMPTY };

fn all_status_items() -> Contents {
    Contents {
        tray: 2, chevron: true, mic: true, lang: true, net: true, net_speed: true,
        sound: true, quick: true, battery: true, clock: true, desktop: true, ..Contents::EMPTY
    }
}

#[test]
fn the_default_order_keeps_every_status_item_in_its_old_place() {
    let all = all_status_items();
    for vertical in [false, true] {
        let p = layout_dock(48.0, 900.0, vertical, all, BUTTON_W);
        let empty = Contents { status_order: crate::config::resolved_status_order(&[]), ..all };
        assert_eq!(layout_dock(48.0, 900.0, vertical, empty, BUTTON_W), p);
        let cells = [
            p.start, p.divider, p.chevron.unwrap(), p.tray[0], p.tray[1], p.mic.unwrap(),
            p.lang.unwrap(), p.net.unwrap(), p.sound.unwrap(), p.quick.unwrap(),
            p.battery.unwrap(), p.clock.unwrap(), p.desktop.unwrap(),
        ];
        if vertical {
            assert_eq!(cells.map(|r| r.y), [6.0, 42.0, 55.0, 81.0, 111.0, 141.0, 171.0, 207.0, 271.0, 301.0, 331.0, 371.0, 411.0]);
            assert_eq!(p.len, 439.0);
        } else {
            assert_eq!(cells.map(|r| r.x), [6.0, 42.0, 55.0, 81.0, 111.0, 141.0, 171.0, 219.0, 295.0, 325.0, 355.0, 417.0, 491.0]);
            assert_eq!(p.len, 519.0);
        }
    }
}

fn reordered_dock(vertical: bool) -> DockParts {
    use StatusItem::*;
    let status_order = [Clock, Quick, Battery, Sound, Tray, Network, Language, Mic];
    layout_dock(48.0, 900.0, vertical, Contents { status_order, ..all_status_items() }, BUTTON_W)
}

fn reordered_cells(p: &DockParts) -> [(RectF, BarHit); 11] {
    [
        (p.clock.unwrap(), BarHit::Clock),
        (p.quick.unwrap(), BarHit::Quick),
        (p.battery.unwrap(), BarHit::Battery),
        (p.sound.unwrap(), BarHit::Sound),
        (p.chevron.unwrap(), BarHit::Chevron),
        (p.tray[0], BarHit::Tray(0)),
        (p.tray[1], BarHit::Tray(1)),
        (p.net.unwrap(), BarHit::Net),
        (p.lang.unwrap(), BarHit::Lang),
        (p.mic.unwrap(), BarHit::Mic),
        (p.desktop.unwrap(), BarHit::Desktop),
    ]
}

#[test]
fn reordered_cells_fit_together_from_the_divider_to_the_desktop_strip() {
    for vertical in [false, true] {
        let p = reordered_dock(vertical);
        let lengths = if vertical {
            [40.0, 30.0, 40.0, 30.0, 26.0, 30.0, 30.0, 64.0, 36.0, 30.0, 22.0]
        } else {
            [74.0, 30.0, 62.0, 30.0, 26.0, 30.0, 30.0, 76.0, 48.0, 30.0, 22.0]
        };
        let mut at = if vertical { p.divider.y + p.divider.h } else { p.divider.x + p.divider.w };
        for ((r, hit), len) in reordered_cells(&p).into_iter().zip(lengths) {
            let expected = if vertical {
                RectF { x: 0.0, y: at, w: 48.0, h: len }
            } else {
                RectF { x: at, y: 0.0, w: len, h: 48.0 }
            };
            assert_eq!(r, expected, "{hit:?}");
            at += len;
        }
        assert_eq!(p.len, at + DOCK_PAD);
        assert_eq!(p.len, if vertical { 439.0 } else { 519.0 });
    }
}

#[test]
fn stretching_moves_every_reordered_cell_with_the_divider() {
    for vertical in [false, true] {
        let fit = reordered_dock(vertical);
        let full = stretch(&fit, fit.len + 100.0, vertical, false);
        let shifted = if vertical { fit.moved(0.0, 100.0) } else { fit.moved(100.0, 0.0) };
        assert_eq!(full.len, fit.len + 100.0);
        assert_eq!(full.divider, shifted.divider);
        assert_eq!(reordered_cells(&full), reordered_cells(&shifted));
    }
}

#[test]
fn clicks_follow_each_reordered_status_item_on_either_axis() {
    for vertical in [false, true] {
        let p = reordered_dock(vertical);
        let hits = hits_of(&p);
        for (r, hit) in reordered_cells(&p) {
            assert_eq!(hit_at(&hits, r.x, r.y), Some(hit));
            assert_eq!(hit_at(&hits, r.x + r.w / 2.0, r.y + r.h / 2.0), Some(hit));
        }
        let end = p.len - 0.5;
        let (x, y) = if vertical { (24.0, end) } else { (end, 24.0) };
        assert_eq!(hit_at(&hits, x, y), Some(BarHit::Desktop));
    }
}

#[test]
fn the_show_desktop_strip_ends_the_dock() {
    let all = Contents { tasks: 3, tray: 1, chevron: true, mic: true, ..ENDS };
    let without = layout_dock(48.0, 1536.0, false, all, BUTTON_W);
    let with = layout_dock(48.0, 1536.0, false, Contents { desktop: true, ..all }, BUTTON_W);
    let d = with.desktop.expect("the strip");
    assert_eq!(with.len, without.len + DESKTOP_W);
    assert_eq!((d.x, d.w, d.h), (with.len - DOCK_PAD - DESKTOP_W, DESKTOP_W, 48.0));
    assert_eq!(without.desktop, None);
    // On its own it still has a divider before it.
    let alone = layout_dock(48.0, 1536.0, false, Contents { desktop: true, ..Contents::EMPTY }, BUTTON_W);
    assert_eq!(alone.divider.w, DIVIDER);
    // Down a side dock it ends the column.
    let v = layout_dock(48.0, 900.0, true, Contents { desktop: true, ..all }, BUTTON_W).desktop.unwrap();
    assert_eq!((v.w, v.h), (48.0, DESKTOP_W));
}

#[test]
fn the_keyboard_language_sits_between_the_microphone_and_the_battery() {
    let all = Contents { tasks: 3, tray: 1, chevron: true, mic: true, ..ENDS };
    let without = layout_dock(48.0, 1536.0, false, all, BUTTON_W);
    let with = layout_dock(48.0, 1536.0, false, Contents { lang: true, ..all }, BUTTON_W);
    let l = with.lang.expect("the language");
    assert_eq!(with.len, without.len + LANG_LEN);
    assert_eq!((l.x, l.w), (219.0 + TRAY_W, LANG_LEN));
    assert_eq!(with.battery.map(|b| b.x), without.battery.map(|b| b.x + LANG_LEN));
    assert_eq!(without.lang, None);
    assert_eq!(with.moved(10.0, 0.0).lang.map(|m| m.x), Some(l.x + 10.0));
    let v = layout_dock(48.0, 900.0, true, Contents { lang: true, ..all }, BUTTON_W).lang.unwrap();
    assert_eq!((v.w, v.h), (48.0, LANG_LEN_V));
}

#[test]
fn the_network_and_quick_settings_buttons_sit_before_the_battery() {
    let p = layout_dock(48.0, 1536.0, false, Contents { net: true, sound: false, net_speed: false, quick: true, ..ENDS }, BUTTON_W);
    let (net, quick, battery) = (p.net.unwrap(), p.quick.unwrap(), p.battery.unwrap());
    assert_eq!((net.w, quick.w), (TRAY_W, TRAY_W));
    assert_eq!((net.x + net.w, quick.x + quick.w), (quick.x, battery.x));
    assert_eq!(p.len, layout_dock(48.0, 1536.0, false, ENDS, BUTTON_W).len + 2.0 * TRAY_W);
    let moved = stretch(&p, p.len + 100.0, false, true);
    assert_eq!(moved.net.map(|r| r.x), Some(net.x + 100.0));
}

#[test]
fn the_network_widens_for_its_speed_only_when_that_is_on() {
    let off = layout_dock(48.0, 1536.0, false, Contents { net: true, ..ENDS }, BUTTON_W);
    let on = layout_dock(48.0, 1536.0, false, Contents { net: true, net_speed: true, ..ENDS }, BUTTON_W);
    assert_eq!(off.net.unwrap().w, TRAY_W);
    assert_eq!(on.net.unwrap().w, TRAY_W + SPEED_LEN);
    assert_eq!(on.len, off.len + SPEED_LEN);
    assert_eq!(on.net.map(|n| n.x + n.w), on.battery.map(|b| b.x));
    let v = layout_dock(48.0, 900.0, true, Contents { net: true, net_speed: true, ..ENDS }, BUTTON_W).net.unwrap();
    assert_eq!((v.w, v.h), (48.0, TRAY_W + SPEED_LEN_V), "down a side, the speed goes under the icon");
    // Without the network icon the speed shows alone.
    let alone = layout_dock(48.0, 1536.0, false, Contents { net_speed: true, ..ENDS }, BUTTON_W);
    assert_eq!(alone.net.unwrap().w, SPEED_ALONE_LEN);
    assert_eq!(alone.len, off.len - TRAY_W + SPEED_ALONE_LEN);
    let v = layout_dock(48.0, 900.0, true, Contents { net_speed: true, ..ENDS }, BUTTON_W).net.unwrap();
    assert_eq!(v.h, SPEED_LEN_V);
}

#[test]
fn the_sound_button_sits_right_after_the_network() {
    let p = layout_dock(48.0, 1536.0, false, Contents { net: true, sound: true, quick: true, ..ENDS }, BUTTON_W);
    let (net, sound, quick) = (p.net.unwrap(), p.sound.unwrap(), p.quick.unwrap());
    assert_eq!(sound.w, TRAY_W);
    assert_eq!((net.x + net.w, sound.x + sound.w), (sound.x, quick.x), "Wi-Fi, sound, then the rest, as Windows has them (#37)");
    let without = layout_dock(48.0, 1536.0, false, Contents { net: true, sound: false, net_speed: false, quick: true, ..ENDS }, BUTTON_W);
    assert_eq!((without.sound, without.len), (None, p.len - TRAY_W));
    let alone = layout_dock(48.0, 1536.0, false, Contents { sound: true, ..Contents::EMPTY }, BUTTON_W);
    assert_eq!(alone.divider.w, DIVIDER, "it needs the divider before it");
    assert_eq!(stretch(&p, p.len + 100.0, false, true).sound.map(|r| r.x), Some(sound.x + 100.0));
    assert_eq!(p.moved(5.0, 0.0).sound.map(|r| r.x), Some(sound.x + 5.0));
}
