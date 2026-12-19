//! Tests for taskbar bar, dock, and flyout rectangle geometry.

use super::*;
use crate::config::{BarEdge, BarMonitors};
use crate::layout::RectI;
use crate::monitors::MonitorInfo;

#[test]
fn search_is_lifted_just_clear_of_the_dock_and_left_alone_when_clear() {
    let r = |left, top, right, bottom| RectI { left, top, right, bottom };
    let search = r(0, 142, 1000, 1080);
    // A dock along the bottom, 70 px of room.
    assert_eq!(clear_of(search, r(0, 1010, 1920, 1080), Side::Bottom, 10), Some((0, 62)));
    // Already above it, or beside it: stays.
    assert_eq!(clear_of(r(0, 62, 1000, 1000), r(0, 1010, 1920, 1080), Side::Bottom, 10), None);
    assert_eq!(clear_of(search, r(1200, 1010, 1900, 1080), Side::Bottom, 10), None);
    // Docks on the other edges push it the other ways.
    assert_eq!(clear_of(search, r(0, 0, 1920, 60), Side::Top, 10), None, "below a top dock already");
    assert_eq!(clear_of(r(0, 0, 1000, 938), r(0, 0, 1920, 60), Side::Top, 10), Some((0, 70)));
    assert_eq!(clear_of(search, r(0, 0, 60, 1080), Side::Left, 10), Some((70, 142)));
    assert_eq!(clear_of(r(1000, 142, 1920, 1080), r(1860, 0, 1920, 1080), Side::Right, 10), Some((930, 142)));
}

#[test]
fn a_dock_menu_anchors_at_the_pointer_across_the_whole_dock() {
    let dock = RectI { left: 0, top: 300, right: 60, bottom: 800 };
    // Left dock: the full width, one pixel at the pointer's height.
    assert_eq!(pointer_anchor(dock, 1830, 412, true), RectI { left: 0, top: 412, right: 60, bottom: 413 });
    let bottom = RectI { left: 500, top: 1020, right: 1400, bottom: 1080 };
    assert_eq!(pointer_anchor(bottom, 700, 1050, false), RectI { left: 700, top: 1020, right: 701, bottom: 1080 });
}

fn mon(id: &str, left: i32, primary: bool) -> MonitorInfo {
    MonitorInfo { id: id.into(), rect: RectI { left, top: 0, right: left + 1920, bottom: 1080 }, scale: 1.0, primary }
}

#[test]
fn bar_rect_is_a_bottom_strip_scaled_by_dpi() {
    let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    assert_eq!(bar_rect(m, 1.25, 48.0, Side::Bottom), RectI { left: 0, top: 1020, right: 1920, bottom: 1080 });
}

#[test]
fn bar_rect_hugs_the_chosen_side() {
    let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    assert_eq!(bar_rect(m, 1.25, 48.0, Side::Left), RectI { left: 0, top: 0, right: 60, bottom: 1080 });
    assert_eq!(bar_rect(m, 1.25, 48.0, Side::Right), RectI { left: 1860, top: 0, right: 1920, bottom: 1080 });
    assert_eq!(bar_rect(m, 1.25, 48.0, Side::Top), RectI { left: 0, top: 0, right: 1920, bottom: 60 });
}

#[test]
fn auto_edge_follows_windows_and_falls_back_to_the_bottom() {
    assert_eq!(resolve_side(BarEdge::Auto, side_from_abe(0)), Side::Left);
    assert_eq!(resolve_side(BarEdge::Auto, None), Side::Bottom);
    assert_eq!(resolve_side(BarEdge::Right, Some(Side::Left)), Side::Right);
}

#[test]
fn dock_floats_in_the_middle_of_its_bottom_and_at_the_top_of_its_side_when_asked() {
    let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    assert_eq!(dock_rect(m, 1.25, 48.0, 8.0, 400.0, Side::Bottom, true), RectI { left: 710, top: 1010, right: 1210, bottom: 1070 });
    assert_eq!(dock_rect(m, 1.25, 48.0, 8.0, 400.0, Side::Left, true), RectI { left: 10, top: 10, right: 70, bottom: 510 });
    assert_eq!(dock_rect(m, 1.25, 48.0, 8.0, 400.0, Side::Left, false), RectI { left: 10, top: 290, right: 70, bottom: 790 });
}

#[test]
fn reserved_strip_is_the_dock_plus_both_gaps() {
    let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    assert_eq!(reserve_rect(m, 1.25, 48.0, 8.0, Side::Left), RectI { left: 0, top: 0, right: 80, bottom: 1080 });
}

#[test]
fn flyout_opens_beside_a_left_bar() {
    let mon = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    let anchor = RectI { left: 0, top: 900, right: 60, bottom: 1000 };
    assert_eq!(flyout_rect(anchor, 400, 300, mon, 12, Side::Left), RectI { left: 72, top: 700, right: 472, bottom: 1000 });
}

#[test]
fn a_buttons_popup_is_centred_on_it_and_stays_on_screen() {
    const SCREEN: RectI = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    let button = RectI { left: 0, top: 500, right: 45, bottom: 545 };
    let r = beside(button, 280, 200, SCREEN, 10, Side::Left);
    assert_eq!((r.left, (r.top + r.bottom) / 2), (55, 522));
    let low = RectI { top: 1030, bottom: 1075, ..button };
    assert_eq!(beside(low, 280, 200, SCREEN, 10, Side::Left).bottom, 1070);
    let below = RectI { left: 900, top: 1035, right: 945, bottom: 1080 };
    let r = beside(below, 280, 200, SCREEN, 10, Side::Bottom);
    assert_eq!((r.bottom, (r.left + r.right) / 2), (1025, 922));
}

#[test]
fn primary_mode_keeps_only_the_primary_monitor() {
    let all = vec![mon("A", 0, false), mon("B", 1920, true)];
    assert_eq!(wanted_monitors(&all, BarMonitors::Primary), vec![mon("B", 1920, true)]);
    assert_eq!(wanted_monitors(&all, BarMonitors::All), all);
    let none_primary = vec![mon("A", 0, false)];
    assert_eq!(wanted_monitors(&none_primary, BarMonitors::Primary), none_primary);
}

#[test]
fn reconcile_creates_new_and_removes_unplugged_monitors() {
    let (create, remove) = reconcile(&["A".to_string(), "B".to_string()], &[mon("B", 0, true), mon("C", 1920, false)]);
    assert_eq!(create, vec![mon("C", 1920, false)]);
    assert_eq!(remove, vec!["A".to_string()]);
}

#[test]
fn flyout_sits_above_its_anchor_and_stays_on_screen() {
    let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    let anchor = RectI { left: 1800, top: 1032, right: 1900, bottom: 1080 };
    assert_eq!(flyout_rect(anchor, 400, 300, m, 12, Side::Bottom), RectI { left: 1500, top: 720, right: 1900, bottom: 1020 });
    let left = RectI { left: 10, top: 1032, right: 50, bottom: 1080 };
    assert_eq!(flyout_rect(left, 400, 300, m, 12, Side::Bottom).left, 0);
    let tall = flyout_rect(anchor, 400, 2000, m, 12, Side::Bottom);
    assert_eq!(tall.top, 0);
}
