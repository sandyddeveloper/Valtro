//! Tests for dock cell placement, stretching, overflow, and vertical orientation.

use super::*;

const ENDS: Contents = Contents { battery: true, clock: true, ..Contents::EMPTY };

#[test]
fn dock_is_as_long_as_its_contents() {
    let all = Contents { tasks: 3, tray: 1, chevron: true, mic: true, ..ENDS };
    let p = layout_dock(48.0, 1536.0, false, all, BUTTON_W);
    assert_eq!(p.len, 391.0);
    assert_eq!((p.start.x, p.tasks[2].x, p.divider.x, p.clock.map(|c| c.x)), (6.0, 114.0, 150.0, Some(311.0)));
    // The microphone sits between the tray icons and the battery.
    assert_eq!(p.mic.map(|m| (m.x, m.w)), Some((219.0, TRAY_W)));
    // Without the clock it ends after the battery.
    let p = layout_dock(48.0, 1536.0, false, Contents { clock: false, ..all }, BUTTON_W);
    assert_eq!((p.len, p.clock), (317.0, None));
    let p = layout_dock(48.0, 1536.0, false, Contents { mic: false, ..all }, BUTTON_W);
    assert_eq!((p.len, p.mic), (361.0, None));
}

#[test]
fn without_start_the_apps_begin_at_the_edge() {
    let with = layout_dock(48.0, 1536.0, false, Contents { tasks: 2, ..ENDS }, BUTTON_W);
    let without = layout_dock(48.0, 1536.0, false, Contents { tasks: 2, no_start: true, ..ENDS }, BUTTON_W);
    assert_eq!(without.start.w, 0.0, "no room for it (#40)");
    assert_eq!(without.tasks[0].x, DOCK_PAD);
    assert_eq!(without.len, with.len - BUTTON_W);
}

#[test]
fn search_comes_right_after_start_and_the_apps_make_room() {
    let p = layout_dock(48.0, 1536.0, false, Contents { search: true, tasks: 2, ..ENDS }, BUTTON_W);
    let without = layout_dock(48.0, 1536.0, false, Contents { search: false, tasks: 2, ..ENDS }, BUTTON_W);
    assert_eq!((p.search.map(|s| s.x), p.tasks[0].x, p.len), (Some(42.0), 78.0, without.len + BUTTON_W));
    assert_eq!(p.moved(10.0, 0.0).search.map(|s| s.x), Some(52.0));
    // A full dock still ends at the side.
    let p = layout_dock(48.0, 600.0, false, Contents { search: true, tasks: 30, ..ENDS }, BUTTON_W);
    assert!(p.len <= 600.0 && p.more.is_some());
}

#[test]
fn with_only_apps_there_is_no_divider() {
    let p = layout_dock(48.0, 1536.0, false, Contents { search: false, tasks: 1, ..Contents::EMPTY }, BUTTON_W);
    assert_eq!((p.divider.w, p.len), (0.0, 84.0));
}

#[test]
fn crowded_dock_stops_at_the_side_and_shows_more() {
    let p = layout_dock(48.0, 600.0, false, Contents { search: false, tasks: 30, ..ENDS }, BUTTON_W);
    assert!(p.len <= 600.0 && p.more.is_some() && p.tasks.len() < 30);
}

#[test]
fn vertical_dock_runs_top_to_bottom() {
    let p = layout_dock(48.0, 864.0, true, Contents { search: false, tasks: 2, ..ENDS }, BUTTON_W);
    assert_eq!(p.start, RectF { x: 0.0, y: 6.0, w: 48.0, h: 36.0 });
    assert_eq!((p.battery.map(|b| b.h), p.clock.map(|c| c.h), p.len), (Some(40.0), Some(40.0), 213.0));
}

#[test]
fn no_battery_means_no_battery_cell() {
    assert!(layout_dock(48.0, 1536.0, false, Contents::EMPTY, BUTTON_W).battery.is_none());
}

#[test]
fn moved_parts_keep_their_sizes() {
    let p = layout_dock(48.0, 1536.0, false, Contents { search: false, tasks: 1, ..ENDS }, BUTTON_W);
    let m = p.moved(10.0, 2.0);
    assert_eq!(m.start, RectF { x: 16.0, y: 2.0, w: 36.0, h: 48.0 });
    assert_eq!((m.tasks[0].x, m.len), (52.0, p.len));
    assert_eq!((m.battery.map(|b| b.x), m.clock.map(|c| c.x)), (p.battery.map(|b| b.x + 10.0), p.clock.map(|c| c.x + 10.0)));
}

#[test]
fn zero_tasks_still_place_the_start_button() {
    assert_eq!(layout_dock(48.0, 1536.0, false, ENDS, BUTTON_W).start.w, 36.0);
}

#[test]
fn a_full_width_dock_keeps_its_apps_centred_and_the_rest_at_the_end() {
    let all = Contents { tasks: 3, tray: 1, chevron: true, mic: true, lang: true, desktop: true, ..ENDS };
    let fit = layout_dock(48.0, 1536.0, false, all, BUTTON_W);
    let full = stretch(&fit, 1536.0, false, true);
    assert_eq!(full.len, 1536.0);
    // Start and the apps, centred on the dock.
    let (head_start, head_end) = (full.start.x, full.tasks[2].x + full.tasks[2].w);
    assert!(((head_start + head_end) / 2.0 - 768.0).abs() < 0.01);
    assert_eq!(full.tasks[0].x - full.start.x, fit.tasks[0].x - fit.start.x);
    // The tray and the rest, at the end, as they were laid out.
    let end = full.desktop.unwrap();
    assert_eq!(end.x + end.w, 1536.0 - DOCK_PAD);
    assert_eq!(full.clock.unwrap().x - full.divider.x, fit.clock.unwrap().x - fit.divider.x);
    // Down a side, the same along its length, with Start at the top.
    let fit_v = layout_dock(48.0, 900.0, true, all, BUTTON_W);
    let v = stretch(&fit_v, 900.0, true, true);
    assert_eq!(v.desktop.map(|d| d.y + d.h), Some(900.0 - DOCK_PAD));
    assert_eq!(v.start.x, 0.0);
    assert_eq!(v.start.y, DOCK_PAD);
    assert_eq!(v.tasks[2].y, fit_v.tasks[2].y);
    // Centred instead, when asked: the same block, moved to the middle.
    let c = stretch(&fit_v, 900.0, true, false);
    assert!(c.start.y > DOCK_PAD);
    assert_eq!(c.desktop.map(|d| d.y + d.h), Some(900.0 - DOCK_PAD));
}

#[test]
fn centred_down_a_side_the_block_stays_in_the_middle_as_apps_are_added() {
    for tasks in 1..=12 {
        let fit = layout_dock(48.0, 900.0, true, Contents { tasks, ..ENDS }, BUTTON_W);
        let full = stretch(&fit, 900.0, true, false);
        let last = full.more.or(full.tasks.last().copied()).unwrap();
        let centre = (full.start.y + last.y + last.h) / 2.0;
        assert!((centre - 450.0).abs() < 0.01, "{tasks} apps: centre at {centre}");
    }
}

#[test]
fn a_dock_with_no_room_to_stretch_stays_as_it_is() {
    let fit = layout_dock(48.0, 1536.0, false, Contents { search: false, tasks: 30, ..ENDS }, BUTTON_W);
    assert_eq!(stretch(&fit, fit.len, false, true), fit);
    assert_eq!(stretch(&fit, fit.len - 50.0, false, true), fit);
    // Apps too many to centre: they stop before the tray, never on it.
    let crowded = layout_dock(48.0, 400.0, false, Contents { search: false, tasks: 7, ..ENDS }, BUTTON_W);
    let full = stretch(&crowded, crowded.len + 10.0, false, true);
    let last = full.tasks.last().unwrap();
    assert!(last.x + last.w <= full.divider.x + 0.01);
}

#[test]
fn left_side_apps_button_sits_after_search_and_before_tasks() {
    let with_apps = layout_dock(48.0, 1536.0, false, Contents { search: true, apps: true, tasks: 2, ..ENDS }, BUTTON_W);
    let without = layout_dock(48.0, 1536.0, false, Contents { search: true, apps: false, tasks: 2, ..ENDS }, BUTTON_W);
    let apps = with_apps.apps.expect("apps slot allocated");
    let search = with_apps.search.expect("search slot allocated");
    assert_eq!(apps.x, search.x + search.w);
    assert_eq!(with_apps.tasks[0].x, apps.x + apps.w);
    assert_eq!(with_apps.len, without.len + BUTTON_W);
}
