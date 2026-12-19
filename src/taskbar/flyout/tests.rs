//! Tests for flyout menus, Jump List truncation, overflow grid, and pop origin.

use super::*;
use super::MENU_TASK_W;

#[test]
fn flyout_reopens_only_after_a_real_close() {
    let k = FlyoutKind::TrayOverflow;
    assert!(should_reopen(None, &k, 1_000));
    assert!(!should_reopen(Some((&k, 900)), &k, 1_000));
    assert!(should_reopen(Some((&k, 500)), &k, 1_000));
    assert!(should_reopen(Some((&FlyoutKind::Windows("a".into()), 900)), &k, 1_000));
}

#[test]
fn menu_rows_stack_inside_the_padding() {
    let rows = menu_rows(2);
    assert_eq!(rows[1], RectF { x: 6.0, y: 38.0, w: 208.0, h: 32.0 });
    assert_eq!(menu_size(2), (220.0, 76.0));
    assert_eq!(menu_hit(&rows, 20.0, 40.0), Some(1));
    assert_eq!(menu_hit(&rows, 2.0, 40.0), None);
    assert_eq!(menu_hit(&rows, 20.0, 71.0), None);
}

#[test]
fn mixed_menu_layout_sizes_and_skips_headers_and_separators_on_hit() {
    let kinds = [MenuRowKind::Header, MenuRowKind::Item, MenuRowKind::Separator, MenuRowKind::Item];
    let (rows, size) = menu_layout(&kinds, MENU_TASK_W);
    assert_eq!(size, (MENU_TASK_W, 6.0 + 26.0 + 32.0 + 9.0 + 32.0 + 6.0));
    assert_eq!(rows[0], RectF { x: 6.0, y: 6.0, w: 248.0, h: 26.0 });
    assert_eq!(rows[1], RectF { x: 6.0, y: 32.0, w: 248.0, h: 32.0 });
    assert_eq!(rows[2], RectF { x: 6.0, y: 64.0, w: 248.0, h: 9.0 });
    assert_eq!(rows[3], RectF { x: 6.0, y: 73.0, w: 248.0, h: 32.0 });
    assert_eq!(menu_hit_kinds(&rows, &kinds, 20.0, 15.0), None, "header ignored");
    assert_eq!(menu_hit_kinds(&rows, &kinds, 20.0, 42.0), Some(1));
    assert_eq!(menu_hit_kinds(&rows, &kinds, 20.0, 68.0), None, "separator ignored");
    assert_eq!(menu_hit_kinds(&rows, &kinds, 20.0, 82.0), Some(3));
}

#[test]
fn menu_max_height_respects_anchor_edge_and_scale() {
    let screen = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    let bottom = RectI { left: 900, top: 1032, right: 948, bottom: 1080 };
    assert_eq!(menu_max_height(bottom, screen, 1.0, Side::Bottom), 1016.0);
    assert_eq!(menu_max_height(bottom, screen, 1.5, Side::Bottom), 672.0);
    let top = RectI { left: 900, top: 0, right: 948, bottom: 48 };
    assert_eq!(menu_max_height(top, screen, 1.0, Side::Top), 1016.0);
}

#[test]
fn fit_jump_sections_drops_longest_non_tasks_first_and_tasks_last() {
    let sections = [(5, false, true), (5, false, true), (2, true, true)];
    // Full height: 12 + 3*32 + 3*(26+9) + 12*32 = 12 + 96 + 105 + 384 = 597
    assert_eq!(fit_jump_sections(&sections, 3, 600.0), vec![5, 5, 2], "fits");
    assert_eq!(fit_jump_sections(&sections, 3, 505.0), vec![4, 3, 2], "lower longest non-tasks trimmed first");
    // With 1 section (Tasks=2) + 3 fixed: 12 + 96 + 35 + 64 = 207
    assert_eq!(fit_jump_sections(&sections, 3, 210.0), vec![0, 0, 2], "tasks kept until last");
    assert_eq!(fit_jump_sections(&sections, 3, 180.0), vec![0, 0, 1], "tasks trimmed if still too tall");
    assert_eq!(fit_jump_sections(&sections, 3, 100.0), vec![0, 0, 0], "all trimmed on tiny space");

    // Headerless section omits MENU_HEADER_H (26): 12 + 3*32 + (9 + 2*32) = 181
    let headerless = [(2, false, false)];
    assert_eq!(fit_jump_sections(&headerless, 3, 181.0), vec![2], "headerless height skips header row");
    assert_eq!(fit_jump_sections(&headerless, 3, 180.0), vec![1]);
}

#[test]
fn the_overflow_is_a_grid_of_five_columns() {
    let c = overflow_cells(7);
    assert_eq!(c.len(), 7);
    assert_eq!(c[0], RectF { x: 6.0, y: 6.0, w: 36.0, h: 36.0 });
    assert_eq!(c[5], RectF { x: 6.0, y: 42.0, w: 36.0, h: 36.0 });
    assert_eq!(c[6], RectF { x: 42.0, y: 42.0, w: 36.0, h: 36.0 });
    assert_eq!(overflow_size(7), (192.0, 84.0));
    assert_eq!(overflow_size(3), (120.0, 48.0));
    assert_eq!(menu_hit(&c, 50.0, 50.0), Some(6));
}

#[test]
fn a_flyout_springs_out_of_the_button_that_opened_it() {
    let r = |left, top, right, bottom| RectI { left, top, right, bottom };
    // Left dock: the popup is to the right of the button, so it grows
    // from its left side, level with the button.
    assert_eq!(pop_origin(r(100, 300, 320, 420), r(0, 380, 60, 425)), (0.0, 102.5));
    // Bottom dock: the popup is above, so it grows from its bottom edge.
    assert_eq!(pop_origin(r(400, 880, 620, 1000), r(500, 1020, 545, 1080)), (122.5, 120.0));
}

#[test]
fn window_rows_stack_and_tell_open_from_close() {
    let rows = row_rects(3, 280.0);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1], RectF { x: 6.0, y: 42.0, w: 268.0, h: 36.0 });
    assert_eq!(list_height(3), 120.0);
    assert_eq!(row_hit(&rows, 20.0, 50.0), Some(RowHit::Open(1)));
    assert_eq!(row_hit(&rows, 260.0, 10.0), Some(RowHit::Close(0)));
    assert_eq!(row_hit(&rows, 2.0, 2.0), None);
    assert_eq!(row_hit(&rows, 20.0, 119.0), None);
    assert_eq!(hit_rect(&rows, RowHit::Close(0)), Some(RectF { x: 242.0, y: 6.0, w: 32.0, h: 36.0 }));
}
