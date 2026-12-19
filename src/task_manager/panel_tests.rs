use super::calc::{AppRow, ProcId};
use super::metrics::{Histories, History, MIB, fmt_mem, fmt_rate};
use super::panel::TaskPanel;
use super::render::{ROW_H, TILE_VALUE, rows_from, rows_that_fit, value_size};
use super::sampler::SystemSample;
use crate::config::Rgba;
use crate::panels::{Panel, PanelId};

#[test]
fn memory_reads_like_task_manager() {
    assert_eq!(fmt_mem(0), "0 MB");
    assert_eq!(fmt_mem(350 * MIB), "350 MB");
    assert_eq!(fmt_mem(1536 * MIB), "1.5 GB");
}

#[test]
fn rates_pick_a_unit() {
    assert_eq!(fmt_rate(0), "0 KB/s");
    assert_eq!(fmt_rate(500 * 1024), "500 KB/s");
    assert_eq!(fmt_rate(12 * MIB + MIB / 2), "12.5 MB/s");
}

#[test]
fn a_long_value_gets_smaller_instead_of_running_into_its_label() {
    assert_eq!(value_size(40.0, 50.0), TILE_VALUE);
    assert_eq!(value_size(60.0, 50.0), TILE_VALUE * 50.0 / 60.0);
    assert_eq!(value_size(0.0, 50.0), TILE_VALUE);
}

#[test]
fn history_keeps_sixty_points() {
    let mut h = History::default();
    for i in 0..70 {
        h.push(i as f32);
    }
    let pts = h.points(100.0);
    assert_eq!(pts.len(), 60);
    assert_eq!(pts[0], 0.10);
    assert_eq!(pts[59], 0.69);
}

#[test]
fn rows_sent_again_for_a_search_never_move_the_graphs() {
    let mut h = Histories::default();
    let reading = |cpu: f32| SystemSample { cpu, reading: true, ..SystemSample::default() };
    h.record(&reading(10.0));
    h.record(&reading(20.0));
    // Typing in the search box: the same totals with other rows (#39).
    for _ in 0..5 {
        h.record(&SystemSample { cpu: 20.0, reading: false, ..SystemSample::default() });
    }
    let pts = h.cpu.points(100.0);
    assert_eq!(pts[58], 0.10, "the graph didn't step on");
    assert_eq!(pts[59], 0.20);
}

#[test]
fn first_reading_fills_the_whole_graph() {
    let mut h = History::default();
    h.push(42.0);
    let pts = h.points(100.0);
    assert_eq!(pts.len(), 60);
    assert!(pts.iter().all(|&p| p == 0.42));
}

#[test]
fn rate_history_scales_to_its_peak_with_a_floor() {
    let mut h = History::default();
    h.push(0.0);
    h.push(10.0);
    assert_eq!(h.points(100.0)[58..], [0.0, 0.1], "peak below the floor uses the floor");
    h.push(400.0);
    assert_eq!(h.points(100.0)[57..], [0.0, 0.025, 1.0]);
}

#[test]
fn the_list_scrolls_by_the_pixel_and_stops_at_the_ends() {
    // 12 rows, room for 5: at most 7 rows of scrolling.
    assert_eq!(rows_from(0.0, 12, 5), (0, 0.0, 0.0));
    assert_eq!(rows_from(ROW_H * 2.5, 12, 5), (2, ROW_H * 0.5, ROW_H * 2.5));
    assert_eq!(rows_from(-30.0, 12, 5), (0, 0.0, 0.0));
    assert_eq!(rows_from(ROW_H * 99.0, 12, 5), (7, 0.0, ROW_H * 7.0));
    // A list that fits doesn't move.
    assert_eq!(rows_from(ROW_H * 3.0, 4, 5), (0, 0.0, 0.0));
}

#[test]
fn rows_fit_the_space_and_respect_the_cap() {
    assert_eq!(rows_that_fit(126.0, 8), 6);
    assert_eq!(rows_that_fit(126.0, 3), 3);
    assert_eq!(rows_that_fit(10.0, 8), 0);
}

#[test]
#[ignore = "a picture for the README"]
fn picture_tasks() {
    use crate::ui::painter::shot;
    let row = |i: u32, name: &str, cpu, mem: u64| AppRow {
        key: name.to_lowercase(),
        display: name.into(),
        exe_path: Some(name.into()),
        procs: vec![ProcId { pid: i, create_time: 0 }],
        cpu,
        mem: mem * MIB,
        protected: false,
        admin: false,
    };
    let apps = vec![
        row(1, "Browser", 6.2, 1240),
        row(2, "Photo editor", 3.8, 910),
        row(3, "Music", 0.9, 310),
        row(4, "Mail", 0.4, 220),
        row(5, "Notes", 0.1, 84),
    ];
    let mut t = TaskPanel::new();
    for i in 0..60 {
        let w = |k: f32, base: f32, swing: f32| {
            base + swing * ((i as f32 * k).sin() + (i as f32 * k * 2.3).sin())
        };
        t.hist.cpu.push(w(0.31, 22.0, 8.0));
        t.hist.mem.push(w(0.05, 46.0, 1.5));
        t.hist.gpu.push(w(0.22, 18.0, 7.0));
        t.hist.disk.push(w(0.9, 3.0e6, 1.4e6));
        t.hist.net.push(w(0.6, 2.0e6, 0.9e6));
    }
    t.sample = Some(SystemSample {
        cpu: 23.0,
        mem_used: 7500 * MIB,
        mem_total: 16384 * MIB,
        gpu: Some(17.0),
        gpu_temp_c: Some(51),
        disk_bps: 3 * MIB,
        net_bps: 2 * MIB,
        apps,
        reading: true,
    });
    shot::tab(PanelId::TaskMgr, |p, area, hits| {
        for (name, glyph, c) in [
            ("Browser", '\u{E774}', Rgba(0x3B, 0x82, 0xF6, 0xFF)),
            ("Photo editor", '\u{E91B}', Rgba(0xA8, 0x55, 0xF7, 0xFF)),
            ("Music", '\u{E8D6}', Rgba(0xF9, 0x73, 0x55, 0xFF)),
            ("Mail", '\u{E715}', Rgba(0x0E, 0xA5, 0xA5, 0xFF)),
            ("Notes", '\u{E70B}', Rgba(0xEA, 0xB3, 0x08, 0xFF)),
        ] {
            t.icons.insert(name.into(), Some(shot::app_icon(p, 40, glyph, c)));
        }
        t.draw(p, area, hits);
    });
}
