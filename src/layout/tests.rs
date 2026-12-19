//! Unit tests for island geometry, bounds, scaling, and corner radii.

use super::*;
use crate::config::{IslandCfg, Shape};

#[test]
fn the_island_starts_below_a_bar_at_the_top() {
    let screen = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    let work = RectI { top: 48, ..screen };
    assert_eq!(below_top_bar(screen, work, 5), RectI { top: 53, ..screen });
    assert_eq!(below_top_bar(screen, RectI { bottom: 1032, ..screen }, 5), screen);
    assert_eq!(below_top_bar(screen, RectI { top: 600, ..screen }, 5), screen);
    let left_bar = RectI { left: 60, top: 48, ..screen };
    assert_eq!(below_top_bar(screen, left_bar, 5), RectI { top: 53, ..screen });
}

#[test]
fn the_thin_line_is_never_thinner_than_two_or_thicker_than_twelve() {
    let with = |slim_h| IslandCfg { slim_h, ..IslandCfg::default() };
    assert_eq!(island_size_dip(&with(0.5), SizeClass::Slim).1, 2.0);
    assert_eq!(island_size_dip(&with(3.0), SizeClass::Slim).1, 3.0);
    assert_eq!(island_size_dip(&with(40.0), SizeClass::Slim).1, 12.0);
}

#[test]
fn the_window_has_room_for_the_island_at_every_size() {
    let monitor = RectI { left: -1920, top: 0, right: 0, bottom: 1080 };
    for shape in [Shape::Hanging, Shape::Floating] {
        let cfg = IslandCfg { shape, ..IslandCfg::default() };
        for scale in [1.0, 1.25, 1.5] {
            let frame = frame_rect(monitor, scale, &cfg);
            for size in SizeClass::ALL {
                let r = island_rect(monitor, scale, &cfg, size);
                assert_eq!(frame.union(&r), frame, "{shape:?} {scale} {size:?}");
            }
            let open = island_rect(monitor, scale, &cfg, SizeClass::Expanded);
            assert_eq!((frame.left, frame.right, frame.bottom), (open.left, open.right, open.bottom));
            assert_eq!(frame.top, monitor.top);
        }
    }
}

#[test]
fn a_bitmap_sits_centred_at_its_own_pixel_size_on_whole_pixels() {
    let r = RectF { x: 108.0, y: 12.0, w: 20.0, h: 20.0 }.centred_pixels(24, 24, 1.25);
    assert_eq!(((r.w * 1.25).round(), (r.h * 1.25).round()), (24.0, 24.0));
    for v in [r.x, r.y] {
        let px = v * 1.25;
        assert!((px - px.round()).abs() < 1e-3, "{v} is {px} px");
    }
    assert!(((r.x + r.w / 2.0) - 118.0).abs() <= 0.5 / 1.25 + 1e-4);
}

#[test]
fn the_idle_island_is_never_larger_than_the_closed_one() {
    let floating = IslandCfg { shape: Shape::Floating, ..IslandCfg::default() };
    assert_eq!(island_size_dip(&floating, SizeClass::Idle), (148.0, 30.0));
    assert_eq!(island_size_dip(&IslandCfg::default(), SizeClass::Idle), (172.0, 30.0));
    let small = IslandCfg { collapsed_w: 140.0, collapsed_h: 26.0, ..floating };
    assert_eq!(island_size_dip(&small, SizeClass::Idle), (140.0, 26.0));
}

#[test]
fn clock_size_scales_the_idle_island_and_clamps_out_of_range_values() {
    let base = IslandCfg { shape: Shape::Floating, ..IslandCfg::default() };
    assert_eq!(IslandCfg { clock_size: 50.0, ..base.clone() }.clock_scale(), 1.0);
    assert_eq!(island_size_dip(&IslandCfg { clock_size: 50.0, ..base.clone() }, SizeClass::Idle), (148.0, 30.0));
    let s125 = IslandCfg { clock_size: 125.0, ..base.clone() };
    assert_eq!(island_size_dip(&s125, SizeClass::Idle), (185.0, 37.5));
    assert!(island_size_dip(&s125, SizeClass::Idle).1 > s125.collapsed_h);
    let s150 = IslandCfg { clock_size: 150.0, ..base.clone() };
    assert_eq!(island_size_dip(&s150, SizeClass::Idle), (222.0, 45.0));
    assert_eq!(IslandCfg { clock_size: 250.0, ..base.clone() }.clock_scale(), 1.5);
    assert_eq!(island_size_dip(&IslandCfg { clock_size: 250.0, ..base }, SizeClass::Idle), (222.0, 45.0));
    let hang150 = IslandCfg { shape: Shape::Hanging, clock_size: 150.0, ..IslandCfg::default() };
    assert_eq!(island_size_dip(&hang150, SizeClass::Idle), (222.0 + 2.0 * SHOULDER_DIP, 45.0));
}

#[test]
fn slim_hugs_top_edge_even_when_floating() {
    let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    let cfg = IslandCfg::default();
    let r = island_rect(m, 1.25, &cfg, SizeClass::Slim);
    assert_eq!((r.width(), r.height(), r.top), (150, 8, 0));
    assert_eq!(corner_radius(&cfg, SizeClass::Slim, 1.25), 3.75);
}

#[test]
fn the_kept_room_is_the_screen_wide_strip_down_to_the_closed_island_and_a_gap() {
    let m = RectI { left: -1920, top: 0, right: 0, bottom: 1080 };
    let cfg = IslandCfg { shape: Shape::Floating, ..Default::default() };
    let closed = island_rect(m, 1.5, &cfg, SizeClass::Collapsed);
    let strip = reserved_strip(m, 1.5, &cfg);
    assert_eq!((strip.left, strip.top, strip.right), (-1920, 0, 0));
    assert_eq!(strip.bottom, closed.bottom + 6);
}

#[test]
fn an_island_keeping_room_stays_at_the_top_of_its_own_strip() {
    let screen = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
    let work = RectI { top: 50, ..screen };
    assert_eq!(island_space(screen, Some(work), 6, true), screen);
    assert_eq!(island_space(screen, Some(work), 6, false), RectI { top: 56, ..screen });
    assert_eq!(island_space(screen, None, 6, false), screen);
}

#[test]
fn the_closed_island_with_a_song_title_is_wider_but_never_wider_than_open() {
    let cfg = IslandCfg::default();
    assert_eq!(island_size_dip(&cfg, SizeClass::Music), (cfg.collapsed_w + MUSIC_TITLE_W, cfg.collapsed_h));
    let narrow = IslandCfg { expanded_w: OPEN_WIDTH_MIN, collapsed_w: 500.0, ..cfg.clone() };
    assert_eq!(island_size_dip(&narrow, SizeClass::Music).0, OPEN_WIDTH_MIN);
    assert_eq!(corner_radius(&cfg, SizeClass::Music, 1.0), corner_radius(&cfg, SizeClass::Collapsed, 1.0));
}

#[test]
fn collapsed_floating_is_centred_with_offset_at_150pct() {
    let m = RectI { left: 0, top: 0, right: 2560, bottom: 1600 };
    let cfg = IslandCfg { shape: Shape::Floating, ..Default::default() };
    let r = island_rect(m, 1.5, &cfg, SizeClass::Collapsed);
    assert_eq!((r.width(), r.height(), r.top), (300, 51, 12));
    assert_eq!(r.left, (2560 - 300) / 2);
}

#[test]
fn hanging_touches_top_on_secondary_monitor() {
    let m = RectI { left: -1920, top: -200, right: 0, bottom: 880 };
    let cfg = IslandCfg { shape: Shape::Hanging, ..Default::default() };
    let r = island_rect(m, 1.0, &cfg, SizeClass::Expanded);
    assert_eq!(r.top, -200);
    assert_eq!(r.left, -1920 + (1920 - 560) / 2);
}

#[test]
fn popups_are_smaller_than_the_open_island_and_a_level_smallest() {
    let cfg = IslandCfg { shape: Shape::Floating, ..IslandCfg::default() };
    assert_eq!(island_size_dip(&cfg, SizeClass::Level), (230.0, 38.0));
    assert_eq!(island_size_dip(&cfg, SizeClass::Popup), (380.0, 60.0));
    assert_eq!(island_size_dip(&IslandCfg::default(), SizeClass::Level).0, 254.0);
}

#[test]
fn radius_scales_and_never_exceeds_half_height() {
    let cfg = IslandCfg::default();
    assert_eq!(corner_radius(&cfg, SizeClass::Collapsed, 2.0), 34.0);
    assert_eq!(corner_radius(&cfg, SizeClass::Popup, 1.0), 28.0);
    let tall = IslandCfg { radius_collapsed: 99.0, ..Default::default() };
    assert_eq!(corner_radius(&tall, SizeClass::Collapsed, 1.0), 17.0);
}

#[test]
fn rect_union_and_contains() {
    let a = RectI { left: 0, top: 0, right: 10, bottom: 10 };
    let b = RectI { left: 5, top: -5, right: 20, bottom: 8 };
    assert_eq!(a.union(&b), RectI { left: 0, top: -5, right: 20, bottom: 10 });
    assert!(a.contains(0, 0) && !a.contains(10, 10));
    let f = RectF { x: 1.0, y: 1.0, w: 4.0, h: 4.0 };
    assert!(f.contains(1.0, 4.9) && !f.contains(5.0, 2.0));
    assert_eq!(f.inset(1.0), RectF { x: 2.0, y: 2.0, w: 2.0, h: 2.0 });
}

#[test]
fn shoulders_only_on_a_hanging_notch_that_is_not_slim() {
    let hang = IslandCfg { shape: Shape::Hanging, ..Default::default() };
    let float = IslandCfg { shape: Shape::Floating, ..Default::default() };
    assert_eq!(shoulder_dip(&hang, SizeClass::Collapsed), SHOULDER_DIP);
    assert_eq!(shoulder_dip(&hang, SizeClass::Expanded), SHOULDER_DIP);
    assert_eq!(shoulder_dip(&hang, SizeClass::Slim), 0.0);
    assert_eq!(shoulder_dip(&float, SizeClass::Expanded), 0.0);
}

#[test]
fn default_shape_is_the_hanging_notch() {
    assert_eq!(IslandCfg::default().shape, Shape::Hanging);
}

#[test]
fn the_open_island_is_never_too_narrow_for_its_tabs() {
    let width = |w| island_size_dip(&IslandCfg { expanded_w: w, ..IslandCfg::default() }, SizeClass::Expanded).0;
    assert_eq!((width(440.0), width(560.0), width(800.0)), (OPEN_WIDTH_MIN, 560.0, 800.0));
}
