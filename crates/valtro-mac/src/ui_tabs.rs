//! Rendering helpers for macOS Search/Command Palette, Calendar, Todo, Widgets, Clipboard, Tasks, and Settings.

use chrono::{Datelike, Local};
use valtro_core::color::Rgba;
use valtro_core::geometry::RectF;
use valtro_gfx::{Align, Canvas, TextStyle};

use crate::calendar::{build_month, new_year_countdown};
use crate::clipboard::mask_preview;
use crate::palette::filter_commands;
use crate::ui::{ACCENT, CARD, GREEN, MacAction, MacHit, MacIslandState, SUBTEXT, TEXT};

pub(crate) fn draw_search_tab(st: &mut MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    let bar = RectF { x: b.x + 12.0, y: b.y + 10.0, w: b.w - 24.0, h: 30.0 };
    c.round_rect(bar, 15.0, Rgba(0xFF, 0xFF, 0xFF, 0x1A));
    let prompt = if st.palette_query.is_empty() { "Type > command (e.g. Lock, Sleep, Finder, Focus)..." } else { st.palette_query.as_str() };
    c.text(prompt, RectF { x: bar.x + 12.0, w: bar.w - 24.0, ..bar }, &TextStyle { size: 12.0, color: TEXT, align: Align::Left });

    let items = filter_commands(&st.palette_query);
    for (i, item) in items.into_iter().take(4).enumerate() {
        let r = RectF { x: b.x + 12.0, y: b.y + 48.0 + i as f32 * 34.0, w: b.w - 24.0, h: 28.0 };
        c.round_rect(r, 8.0, Rgba(0xFF, 0xFF, 0xFF, 0x12));
        c.text(item.title, RectF { x: r.x + 10.0, w: r.w - 90.0, ..r }, &TextStyle { size: 12.5, color: TEXT, align: Align::Left });
        c.text(item.category, RectF { x: r.x + r.w - 84.0, w: 74.0, ..r }, &TextStyle { size: 11.0, color: ACCENT, align: Align::Right });
        st.hits.push(MacHit { rect: r, action: MacAction::RunPalette(item.cmd) });
    }
}

pub(crate) fn draw_calendar_tab(st: &mut MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    let now = Local::now().naive_local();
    let grid = build_month(st.cal_year, st.cal_month);
    let prev_r = RectF { x: b.x + 12.0, y: b.y + 8.0, w: 28.0, h: 24.0 };
    let next_r = RectF { x: b.x + 44.0, y: b.y + 8.0, w: 28.0, h: 24.0 };
    c.round_rect(prev_r, 8.0, Rgba(0xFF, 0xFF, 0xFF, 0x18));
    c.round_rect(next_r, 8.0, Rgba(0xFF, 0xFF, 0xFF, 0x18));
    c.text("<", prev_r, &TextStyle { size: 12.0, color: TEXT, align: Align::Center });
    c.text(">", next_r, &TextStyle { size: 12.0, color: TEXT, align: Align::Center });
    st.hits.push(MacHit { rect: prev_r, action: MacAction::CalPrev });
    st.hits.push(MacHit { rect: next_r, action: MacAction::CalNext });

    c.text(&grid.title, RectF { x: b.x + 82.0, y: b.y + 8.0, w: 180.0, h: 24.0 }, &TextStyle { size: 13.5, color: TEXT, align: Align::Left });
    let (ny_yr, ny_cd) = new_year_countdown(now);
    c.text(&format!("{ny_yr}: {ny_cd}"), RectF { x: b.x + b.w - 170.0, y: b.y + 8.0, w: 158.0, h: 24.0 }, &TextStyle { size: 11.5, color: ACCENT, align: Align::Right });

    let cw = (b.w - 24.0) / 7.0;
    for (idx, cell) in grid.cells.iter().enumerate() {
        let Some(day) = cell else { continue };
        let col = (idx % 7) as f32;
        let row = (idx / 7) as f32;
        if row >= 6.0 { break; }
        let r = RectF { x: b.x + 12.0 + col * cw, y: b.y + 38.0 + row * 24.0, w: cw - 2.0, h: 22.0 };
        let is_today = grid.year == now.year() && grid.month == now.month() && *day == now.day();
        if is_today {
            c.round_rect(r, 8.0, ACCENT);
        }
        c.text(&day.to_string(), r, &TextStyle { size: 11.5, color: TEXT, align: Align::Center });
    }
}

pub(crate) fn draw_widgets_tab(st: &mut MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    let mode = if st.widgets.focus_mode { "Focus Timer" } else { "Quick Timer" };
    c.text(&format!("{mode}: {}", st.widgets.formatted_timer()), RectF { x: b.x + 16.0, y: b.y + 14.0, w: 260.0, h: 26.0 }, &TextStyle { size: 16.0, color: TEXT, align: Align::Left });
    c.text(&st.widgets.disk_summary, RectF { x: b.x + 16.0, y: b.y + 44.0, w: b.w - 32.0, h: 20.0 }, &TextStyle { size: 12.0, color: SUBTEXT, align: Align::Left });

    let mut x = b.x + 16.0;
    for (lbl, act, lit) in [
        (if st.widgets.timer_running { "Pause" } else { "Start" }, MacAction::TimerToggle, st.widgets.timer_running),
        ("Reset", MacAction::TimerReset, false),
        ("5m", MacAction::TimerPreset(5), false),
        ("15m", MacAction::TimerPreset(15), false),
        ("25m", MacAction::TimerPreset(25), false),
    ] {
        let r = RectF { x, y: b.y + 78.0, w: 62.0, h: 28.0 };
        c.round_rect(r, 14.0, if lit { GREEN } else { Rgba(0xFF, 0xFF, 0xFF, 0x1A) });
        c.text(lbl, r, &TextStyle { size: 12.0, color: TEXT, align: Align::Center });
        st.hits.push(MacHit { rect: r, action: act });
        x += 70.0;
    }

    let (ny_yr, ny_cd) = new_year_countdown(Local::now().naive_local());
    c.text(&format!("New Year {ny_yr} in {ny_cd}"), RectF { x: b.x + 16.0, y: b.y + 124.0, w: b.w - 32.0, h: 22.0 }, &TextStyle { size: 12.5, color: ACCENT, align: Align::Left });
}

pub(crate) fn draw_clipboard_tab(st: &mut MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    let rev = RectF { x: b.x + b.w - 110.0, y: b.y + 10.0, w: 96.0, h: 24.0 };
    c.round_rect(rev, 12.0, Rgba(0xFF, 0xFF, 0xFF, 0x18));
    c.text(if st.clipboard.reveal_secrets { "Hide Secrets" } else { "Show Secrets" }, rev, &TextStyle { size: 11.0, color: TEXT, align: Align::Center });
    st.hits.push(MacHit { rect: rev, action: MacAction::ToggleSecrets });
    c.text("Clipboard History (click to copy)", RectF { x: b.x + 14.0, y: b.y + 10.0, w: b.w - 134.0, h: 24.0 }, &TextStyle { size: 12.5, color: SUBTEXT, align: Align::Left });

    for (i, item) in st.clipboard.items.iter().take(4).enumerate() {
        let r = RectF { x: b.x + 12.0, y: b.y + 42.0 + i as f32 * 34.0, w: b.w - 24.0, h: 28.0 };
        c.round_rect(r, 8.0, Rgba(0xFF, 0xFF, 0xFF, 0x12));
        let shown = if item.secret && !st.clipboard.reveal_secrets { mask_preview(&item.text) } else { item.text.replace('\n', " ") };
        c.text(&shown, RectF { x: r.x + 10.0, w: r.w - 20.0, ..r }, &TextStyle { size: 12.0, color: TEXT, align: Align::Left });
        st.hits.push(MacHit { rect: r, action: MacAction::CopyClip(i) });
    }
}

pub(crate) fn draw_tasks_tab(st: &mut MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    c.text("Top macOS Processes", RectF { x: b.x + 14.0, y: b.y + 10.0, w: b.w - 28.0, h: 22.0 }, &TextStyle { size: 12.5, color: SUBTEXT, align: Align::Left });
    for (i, proc_item) in st.procs.iter().take(4).enumerate() {
        let r = RectF { x: b.x + 12.0, y: b.y + 38.0 + i as f32 * 35.0, w: b.w - 24.0, h: 29.0 };
        c.round_rect(r, 8.0, Rgba(0xFF, 0xFF, 0xFF, 0x12));
        c.text(&proc_item.name, RectF { x: r.x + 10.0, w: r.w - 170.0, ..r }, &TextStyle { size: 12.0, color: TEXT, align: Align::Left });
        c.text(&format!("{:.1}% · {} MB", proc_item.cpu_pct, proc_item.mem_mb), RectF { x: r.x + r.w - 165.0, w: 105.0, ..r }, &TextStyle { size: 11.5, color: SUBTEXT, align: Align::Right });
        let kill_r = RectF { x: r.x + r.w - 52.0, y: r.y + 3.0, w: 44.0, h: 23.0 };
        c.round_rect(kill_r, 8.0, Rgba(0xFF, 0x45, 0x3A, 0x44));
        c.text("End", kill_r, &TextStyle { size: 11.0, color: TEXT, align: Align::Center });
        st.hits.push(MacHit { rect: kill_r, action: MacAction::KillPid(proc_item.pid) });
    }
}

pub(crate) fn draw_settings_tab(st: &mut MacIslandState, c: &mut Canvas, b: RectF) {
    c.round_rect(b, 16.0, CARD);
    let rows = [
        ("Open on hover", st.settings.hover_to_open, MacAction::ToggleHoverOpen),
        ("Launch at login", st.settings.autostart, MacAction::ToggleAutostart),
        ("24-hour clock", st.settings.use_24h, MacAction::Toggle24h),
        ("Glass Dock", st.settings.dock_enabled, MacAction::ToggleDock),
        ("Widget Wheel", st.settings.wheel_enabled, MacAction::ToggleWheel),
        ("Sticky Note", st.settings.sticky_enabled, MacAction::ToggleSticky),
        ("New Year badge", st.settings.new_year_banner, MacAction::ToggleNewYearBanner),
    ];
    let col_w = (b.w - 30.0) / 2.0;
    for (i, (label, on, act)) in rows.into_iter().enumerate() {
        let col = (i % 2) as f32;
        let row = (i / 2) as f32;
        let r = RectF { x: b.x + 12.0 + col * (col_w + 6.0), y: b.y + 12.0 + row * 44.0, w: col_w, h: 36.0 };
        c.round_rect(r, 10.0, Rgba(0xFF, 0xFF, 0xFF, 0x10));
        c.text(label, RectF { x: r.x + 10.0, w: r.w - 66.0, ..r }, &TextStyle { size: 12.0, color: TEXT, align: Align::Left });
        let pill = RectF { x: r.x + r.w - 52.0, y: r.y + 6.0, w: 44.0, h: 24.0 };
        c.round_rect(pill, 12.0, if on { GREEN } else { Rgba(0xFF, 0xFF, 0xFF, 0x22) });
        c.text(if on { "On" } else { "Off" }, pill, &TextStyle { size: 11.0, color: TEXT, align: Align::Center });
        st.hits.push(MacHit { rect: pill, action: act });
    }
}
