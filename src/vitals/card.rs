//! Direct2D rendering and interactive hit targets for the 3-column System Vitals dashboard.

use super::actions::{VitalsAction, VitalsState};
use super::{FanMode, FanSupport, VITALS_HISTORY, laptop_model};
use crate::config::Rgba;
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};
use crate::widgets::panel::{BUTTON_ALPHA, GAP, draw_tile_surface, faint, text_style};

const C_FPS: Rgba = Rgba(0x38, 0xBD, 0xF8, 0xFF);
const C_COOL: Rgba = Rgba(0x38, 0xBD, 0xF8, 0xFF);
const C_WARM: Rgba = Rgba(0xFF, 0xB8, 0x4D, 0xFF);
const C_HOT: Rgba = Rgba(0xFF, 0x45, 0x3A, 0xFF);
const C_MEM: Rgba = Rgba(0xB3, 0x8C, 0xFF, 0xFF);
const C_FAN: Rgba = Rgba(0x5C, 0xE0, 0x8A, 0xFF);
const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);

pub(crate) fn mem_pct(used: u64, total: u64) -> f32 {
    if total == 0 { 0.0 } else { (used as f64 * 100.0 / total as f64) as f32 }
}

pub(crate) fn heat_color(c: Option<f32>) -> Rgba {
    match c {
        Some(t) if t >= 85.0 => C_HOT,
        Some(t) if t >= 70.0 => C_WARM,
        _ => C_COOL,
    }
}

fn fmt_temp(c: Option<f32>) -> String {
    c.map_or_else(|| "—".into(), |t| format!("{t:.1}°C"))
}

fn fmt_gb(used: u64, total: u64) -> String {
    let div = (1u64 << 30) as f64;
    format!("{:.1}/{:.0} GB", used as f64 / div, total as f64 / div)
}

/// Draws the standalone System Vitals dashboard (3-column wide or vertical stack inside Sidebar).
pub fn draw_vitals(p: &mut Painter, area: RectF, st: &VitalsState, hits: &mut Vec<HitRegion>) {
    if area.w < 380.0 {
        let h1 = 108.0;
        let h2 = 138.0;
        draw_fps_card(p, RectF { h: h1, ..area }, st);
        draw_thermals_card(p, RectF { y: area.y + h1 + GAP, h: h2, ..area }, st);
        draw_fan_card(p, RectF { y: area.y + h1 + h2 + 2.0 * GAP, h: (area.h - h1 - h2 - 2.0 * GAP).max(140.0), ..area }, st, hits);
        return;
    }
    let w3 = ((area.w - 2.0 * GAP) / 3.0).max(90.0);
    let c1 = RectF { x: area.x, w: w3, ..area };
    let c2 = RectF { x: c1.x + w3 + GAP, w: w3, ..area };
    let c3 = RectF { x: c2.x + w3 + GAP, w: (area.x + area.w - (c2.x + w3 + GAP)).max(90.0), ..area };
    draw_fps_card(p, c1, st);
    draw_thermals_card(p, c2, st);
    draw_fan_card(p, c3, st, hits);
}

fn draw_fps_card(p: &mut Painter, r: RectF, st: &VitalsState) {
    let theme = p.theme.clone();
    let inner = draw_tile_surface(p, r);
    let s = st.sample.as_ref();
    let head = RectF { h: 16.0, ..inner };
    p.text(tr("FPS"), head, &text_style(12.5, 600, theme.text));
    let badge = s.map(|v| tr(v.fps_source.tag())).unwrap_or_else(|| tr("Measuring…"));
    p.text(badge, head, &TextStyle { align: Align::Right, ..text_style(11.0, 600, C_FPS) });

    let compact = inner.h < 96.0;
    let cur = s.map(|v| format!("{:.0}", v.fps)).unwrap_or_else(|| "—".into());
    p.text(&cur, RectF { y: inner.y + 18.0, h: if compact { 28.0 } else { 34.0 }, ..inner }, &text_style(if compact { 25.0 } else { 30.0 }, 700, C_FPS));

    let sub = match s {
        Some(v) => {
            let app = v.fps_target_app.as_deref().map(|n| format!("{n} · ")).unwrap_or_default();
            format!("{app}{} {:.0} · {} {:.0}", tr("Avg"), v.fps_avg, tr("1% low"), v.fps_low_1pct)
        }
        None => tr("Sampling display frames…").into(),
    };
    let sub_y = inner.y + if compact { 46.0 } else { 54.0 };
    p.text(&sub, RectF { y: sub_y, h: 16.0, ..inner }, &TextStyle { ellipsis: true, ..text_style(11.0, 400, theme.subtext) });

    let spark_y = sub_y + if compact { 16.0 } else { 22.0 };
    let spark_h = (inner.y + inner.h - spark_y).max(0.0);
    if spark_h >= 10.0 {
        let spark = RectF { x: inner.x, y: spark_y, w: inner.w, h: spark_h };
        p.push_clip(spark);
        p.area_chart(&st.fps_hist.points(60.0), VITALS_HISTORY, spark, C_FPS);
        p.pop_clip();
    }
}

fn draw_thermals_card(p: &mut Painter, r: RectF, st: &VitalsState) {
    let theme = p.theme.clone();
    let inner = draw_tile_surface(p, r);
    let s = st.sample.as_ref();
    let sys_c = s.and_then(|v| v.system_temp_c);
    let gpu_c = s.and_then(|v| v.gpu_temp_c);
    let col = heat_color(sys_c);

    let head = RectF { h: 16.0, ..inner };
    p.text(tr("System heat"), head, &text_style(12.0, 600, theme.text));
    p.text(&fmt_temp(sys_c), head, &TextStyle { align: Align::Right, ..text_style(12.0, 700, col) });

    let sub_sys = match (s.is_some_and(|v| v.throttling), gpu_c) {
        (true, _) => tr("Thermal throttling active!").into(),
        (false, Some(g)) => format!("GPU {g:.0}°C"),
        (false, None) => tr("Thermal zone").into(),
    };
    p.text(&sub_sys, RectF { y: inner.y + 18.0, h: 15.0, ..inner }, &text_style(11.0, 400, if s.is_some_and(|v| v.throttling) { C_HOT } else { theme.subtext }));

    let spark1_h = ((inner.h - 56.0) * 0.44).clamp(18.0, 42.0);
    let s_rect = RectF { x: inner.x, y: inner.y + 34.0, w: inner.w, h: spark1_h };
    p.push_clip(s_rect);
    p.area_chart(&st.sys_hist.points(100.0), VITALS_HISTORY, s_rect, col);
    p.pop_clip();

    let ram_y = inner.y + 38.0 + spark1_h + 4.0;
    let ram_h_left = (inner.y + inner.h - ram_y).max(0.0);
    if ram_h_left < 24.0 {
        return;
    }
    let ram_c = s.and_then(|v| v.ram_temp_c);
    let ram_head = RectF { x: inner.x, y: ram_y, w: inner.w, h: 15.0 };
    p.text(tr("RAM heat"), ram_head, &text_style(11.5, 600, theme.text));
    let right_txt = ram_c.map(|t| format!("{t:.1}°C")).unwrap_or_else(|| tr("No RAM sensor").into());
    p.text(&right_txt, ram_head, &TextStyle { align: Align::Right, ..text_style(10.5, 600, if ram_c.is_some() { heat_color(ram_c) } else { theme.subtext }) });

    if ram_c.is_some() && ram_h_left >= 44.0 {
        p.area_chart(&st.ram_hist.points(90.0), VITALS_HISTORY, RectF { x: inner.x, y: ram_y + 18.0, w: inner.w, h: ram_h_left - 18.0 }, C_MEM);
    } else if let Some(v) = s {
        let pct = mem_pct(v.ram_used, v.ram_total);
        p.text(&format!("RAM {pct:.0}% · {}", fmt_gb(v.ram_used, v.ram_total)), RectF { x: inner.x, y: ram_y + 16.0, w: inner.w, h: 14.0 }, &text_style(10.0, 400, theme.subtext));
        p.progress(RectF { x: inner.x, y: ram_y + 33.0, w: inner.w, h: 5.0 }, (pct / 100.0).clamp(0.0, 1.0), C_MEM);
    }
}

fn draw_fan_card(p: &mut Painter, r: RectF, st: &VitalsState, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let inner = draw_tile_surface(p, r);
    let s = st.sample.as_ref();
    let support = s.map(|v| v.fan_support.clone()).unwrap_or_else(|| FanSupport::Unsupported { model: laptop_model().into() });

    let head = RectF { h: 16.0, ..inner };
    p.text(tr("Fan & Cooldown"), head, &text_style(12.0, 600, theme.text));
    let fan_read = if st.cooling {
        tr("Cooling active").into()
    } else {
        match (s.and_then(|v| v.fan_rpm), s.and_then(|v| v.fan_pct)) {
            (Some(rpm), _) => format!("{rpm} RPM"),
            (None, Some(pct)) => format!("{pct}%"),
            _ if support.is_supported() => "—".into(),
            _ => tr("N/A").into(),
        }
    };
    let read_col = if st.cooling { C_COOL } else if support.is_supported() { C_FAN } else { theme.subtext };
    p.text(&fan_read, head, &TextStyle { align: Align::Right, ..text_style(11.0, 700, read_col) });

    match &support {
        FanSupport::Unsupported { model } => draw_unsupported_fan(p, inner, model, st, hits),
        FanSupport::ReadOnly { backend, .. } => draw_readonly_fan(p, inner, backend, st, hits),
        FanSupport::Controllable { backend, .. } => draw_controllable_fan(p, inner, backend, st, hits),
    }
}

fn draw_unsupported_fan(p: &mut Painter, inner: RectF, model: &str, st: &VitalsState, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let msg = trf("Your laptop model ({}) doesn't have fan features — not applicable.", &[&model]);
    let body_st = text_style(11.0, 400, theme.subtext);
    if let Some(layout) = p.lines(&msg, inner.w, &body_st) {
        p.draw_lines(&layout, inner.x, inner.y + 24.0, theme.subtext);
    }

    let btn_h = 28.0;
    let bot_y = inner.y + inner.h - btn_h;
    let half = (inner.w - 8.0) / 2.0;
    draw_btn(p, RectF { x: inner.x, y: bot_y, w: half, h: btn_h }, tr("Resolve sensors"), false, VitalsAction::ResolveSensors, hits);

    let cd_r = RectF { x: inner.x + half + 8.0, y: bot_y, w: half, h: btn_h };
    if st.power_cooldown {
        let label = if st.cooling { trf("Cooling to {}°C…", &[&st.cooldown_target_c]) } else { tr("Power Cooldown").to_string() };
        draw_btn(p, cd_r, &label, st.cooling, VitalsAction::ToggleCooldown, hits);
    } else {
        draw_btn(p, cd_r, tr("Enable Power Cooldown"), false, VitalsAction::TogglePowerCooldown, hits);
    }
}

fn draw_readonly_fan(p: &mut Painter, inner: RectF, backend: &str, st: &VitalsState, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    p.text(&format!("{backend} · {}", laptop_model()), RectF { y: inner.y + 18.0, h: 15.0, ..inner }, &TextStyle { ellipsis: true, ..text_style(11.0, 400, theme.subtext) });
    p.area_chart(&st.fan_hist.points(100.0), VITALS_HISTORY, RectF { x: inner.x, y: inner.y + 34.0, w: inner.w, h: (inner.h - 72.0).max(20.0) }, C_FAN);
    let btn_h = 28.0;
    let bot_y = inner.y + inner.h - btn_h;
    if st.power_cooldown {
        let half = (inner.w - 8.0) / 2.0;
        draw_btn(p, RectF { x: inner.x, y: bot_y, w: half, h: btn_h }, tr("Resolve sensors"), false, VitalsAction::ResolveSensors, hits);
        let label = if st.cooling { trf("Cooling to {}°C…", &[&st.cooldown_target_c]) } else { tr("Power Cooldown").to_string() };
        draw_btn(p, RectF { x: inner.x + half + 8.0, y: bot_y, w: half, h: btn_h }, &label, st.cooling, VitalsAction::ToggleCooldown, hits);
    } else {
        draw_btn(p, RectF { y: bot_y, h: btn_h, ..inner }, tr("Resolve sensors"), false, VitalsAction::ResolveSensors, hits);
        p.text(tr("Manual control not exposed by model"), RectF { y: bot_y - 20.0, h: 16.0, ..inner }, &text_style(11.0, 400, theme.subtext));
    }
}

fn draw_controllable_fan(p: &mut Painter, inner: RectF, backend: &str, st: &VitalsState, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    p.text(&format!("{backend} · {}", laptop_model()), RectF { y: inner.y + 18.0, h: 15.0, ..inner }, &TextStyle { ellipsis: true, ..text_style(11.0, 400, theme.subtext) });
    let manual_pct = match st.fan_mode { FanMode::Manual(v) => v, FanMode::Auto => 80 };
    let is_manual = matches!(st.fan_mode, FanMode::Manual(_));

    let seg_y = inner.y + 35.0;
    let half = (inner.w - 6.0) / 2.0;
    draw_btn(p, RectF { x: inner.x, y: seg_y, w: half, h: 22.0 }, tr("Auto"), !is_manual, VitalsAction::SetFanAuto, hits);
    draw_btn(p, RectF { x: inner.x + half + 6.0, y: seg_y, w: half, h: 22.0 }, &trf("Manual {}%", &[&manual_pct]), is_manual, VitalsAction::SetFanManual(manual_pct), hits);

    let sl_y = seg_y + 28.0;
    let sl_r = RectF { x: inner.x, y: sl_y, w: inner.w, h: 16.0 };
    let frac = ((manual_pct as f32 - 30.0) / 70.0).clamp(0.0, 1.0);
    p.slider(sl_r, frac, if is_manual { C_FAN } else { theme.subtext });
    hits.push(HitRegion { rect: sl_r, action: Action::Vitals(VitalsAction::FanSlider), drag: true });

    let spark_y = sl_y + 20.0;
    let bot_h = 26.0;
    let spark_h = (inner.y + inner.h - bot_h - 6.0 - spark_y).max(16.0);
    p.area_chart(&st.fan_hist.points(100.0), VITALS_HISTORY, RectF { x: inner.x, y: spark_y, w: inner.w, h: spark_h }, C_FAN);

    let label = if st.cooling { trf("Cooling to {}°C…", &[&st.cooldown_target_c]) } else { tr("Cool down").to_string() };
    draw_btn(p, RectF { x: inner.x, y: inner.y + inner.h - bot_h, w: inner.w, h: bot_h }, &label, st.cooling, VitalsAction::ToggleCooldown, hits);
}

fn draw_btn(p: &mut Painter, r: RectF, label: &str, active: bool, a: VitalsAction, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let bg = if active { theme.accent } else { faint(theme.text, BUTTON_ALPHA) };
    let fg = if active { WHITE } else { theme.text };
    p.round_rect(r, 8.0, bg);
    p.light_as(r, 8.0);
    p.text(label, r, &TextStyle { align: Align::Center, ellipsis: true, ..text_style(11.0, 600, fg) });
    hits.push(HitRegion { rect: r, action: Action::Vitals(a), drag: false });
}
