//! Option A: Clean Segmented Radial Hub with top-rim Settings & Close buttons,
//! 6 non-overlapping rounded glass widget cards on the bottom arc, and connected side Inspector.

use std::f32::consts::PI;

use windows::Foundation::Numerics::Vector2;

use super::modal::{ModalGeometry, compute_modal_geometry, draw_connector_and_modal};
use crate::config::{Backdrop, BarStyleSpec, Rgba, Theme};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::panels::{Panel, PanelId};
use crate::render::snow::SnowSpec;
use crate::taskbar::lens::{GROWTH, Lens};
use crate::ui::hit::HitRegion;
use crate::ui::painter::{Align, Painter, TextStyle};

pub const DEFAULT_W: f32 = 1220.0;
pub const DEFAULT_H: f32 = 640.0;
pub const WHEEL_SLOT: f32 = 56.0;

const HUB_R: f32 = 80.0;
const OUTER_R: f32 = 94.0;
const ARC_R: f32 = 206.0;
const CARD_W: f32 = 94.0;
const CARD_H: f32 = 74.0;
const CARD_R: f32 = 14.0;
const GAP_DEG: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelCmd { Settings, Close }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelHit { None, Hub, Wedge(usize), Cmd(WheelCmd) }

#[derive(Clone, Debug)]
pub struct WheelFrame {
    pub ctrl_glass: (RectF, f32),
    pub modal: Option<RectF>,
    pub modal_glass: Option<(RectF, f32, f32)>,
    pub bridge: Option<RectF>,
    pub modal_hits: Vec<HitRegion>,
}

pub fn wheel_center(w_dip: f32, h_dip: f32) -> (f32, f32) {
    (w_dip * 0.5, (h_dip * 0.28).clamp(118.0, 156.0))
}

/// Integrated top-right rim circular buttons for Settings (`⚙`) & Close (`✕`).
pub fn controls_rects(w_dip: f32, h_dip: f32) -> (RectF, RectF, RectF) {
    let (cx, cy) = wheel_center(w_dip, h_dip);
    let settings = RectF { x: cx + 58.0, y: cy - 102.0, w: 30.0, h: 30.0 };
    let close = RectF { x: cx + 92.0, y: cy - 72.0, w: 30.0, h: 30.0 };
    (RectF::default(), settings, close)
}

fn arc_bounds(n: usize) -> (f32, f32) {
    match n {
        0 | 1 => (110.0, 70.0),
        2 => (140.0, 40.0),
        _ => (186.0, -6.0),
    }
}

pub fn wedge_angles(i: usize, n: usize) -> (f32, f32) {
    let (start_d, end_d) = arc_bounds(n);
    let sweep = (start_d - end_d - GAP_DEG * (n.saturating_sub(1)) as f32).max(16.0);
    let each = sweep / n.max(1) as f32;
    let hi = start_d - i as f32 * (each + GAP_DEG);
    (hi, hi - each)
}

fn polar(cx: f32, cy: f32, r: f32, deg: f32) -> Vector2 {
    let rad = deg * PI / 180.0;
    Vector2 { x: cx + r * rad.cos(), y: cy + r * rad.sin() }
}

fn card_rect(cx: f32, cy: f32, mid_deg: f32, zoom: f32) -> RectF {
    let c = polar(cx, cy, ARC_R + 6.0 * (zoom - 1.0), mid_deg);
    let (w, h) = (CARD_W * (1.0 + 0.06 * (zoom - 1.0)), CARD_H * (1.0 + 0.06 * (zoom - 1.0)));
    RectF { x: c.x - w * 0.5, y: c.y - h * 0.5, w, h }
}

fn blend(a: Rgba, b: Rgba, t: f32, alpha: u8) -> Rgba {
    let m = |u: u8, v: u8| ((u as f32) + (v as f32 - u as f32) * t).clamp(0.0, 255.0) as u8;
    Rgba(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2), alpha)
}

pub fn default_accent(id: PanelId) -> Rgba {
    match id {
        PanelId::Vitals => Rgba(0x38, 0xBD, 0xF8, 0xFF),
        PanelId::Network => Rgba(0x2D, 0xD4, 0xBF, 0xFF),
        PanelId::Markets => Rgba(0xF5, 0x9E, 0x0B, 0xFF),
        PanelId::BtGrid => Rgba(0x60, 0xA5, 0xFA, 0xFF),
        PanelId::EyeCare => Rgba(0x34, 0xD3, 0x99, 0xFF),
        _ => Rgba(0xA7, 0x8B, 0xFA, 0xFF),
    }
}

fn pill_base(theme: &Theme, alpha_min: u8) -> Rgba {
    let a = if theme.backdrop == Backdrop::Solid { 0xFF } else { theme.tint.3.max(alpha_min) };
    Rgba(theme.tint.0, theme.tint.1, theme.tint.2, a)
}

pub fn lens_target_at(x: f32, y: f32, w_dip: f32, h_dip: f32, n: usize) -> Option<f32> {
    if n == 0 { return None; }
    let (cx, cy) = wheel_center(w_dip, h_dip);
    for i in 0..n {
        let (hi, lo) = wedge_angles(i, n);
        if card_rect(cx, cy, (hi + lo) * 0.5, 1.15).contains(x, y) {
            return Some(i as f32 * WHEEL_SLOT);
        }
    }
    None
}

pub fn hit_at(x: f32, y: f32, w_dip: f32, h_dip: f32, n: usize, lens: &Lens) -> WheelHit {
    let (_, settings, close) = controls_rects(w_dip, h_dip);
    if settings.contains(x, y) { return WheelHit::Cmd(WheelCmd::Settings); }
    if close.contains(x, y) { return WheelHit::Cmd(WheelCmd::Close); }

    let (cx, cy) = wheel_center(w_dip, h_dip);
    if (x - cx).hypot(y - cy) <= OUTER_R { return WheelHit::Hub; }
    for i in 0..n {
        let zoom = lens.scale(i as f32 * WHEEL_SLOT, WHEEL_SLOT);
        let (hi, lo) = wedge_angles(i, n);
        if card_rect(cx, cy, (hi + lo) * 0.5, zoom).contains(x, y) {
            return WheelHit::Wedge(i);
        }
    }
    WheelHit::None
}

fn short_label(id: PanelId) -> &'static str {
    match id {
        PanelId::Network => k!("Network"),
        PanelId::Dev => k!("Dev"),
        PanelId::Markets => k!("Markets"),
        PanelId::EyeCare => k!("Eye Care"),
        PanelId::BtGrid => k!("Bluetooth"),
        PanelId::Vitals => k!("Vitals"),
        _ => id.title(),
    }
}

pub fn modal_geometry_for(w_dip: f32, h_dip: f32, idx: usize, n: usize, id: PanelId) -> ModalGeometry {
    let (cx, cy) = wheel_center(w_dip, h_dip);
    let (hi, lo) = wedge_angles(idx, n);
    let mid = (hi + lo) * 0.5;
    let card = card_rect(cx, cy, mid, 1.0);
    compute_modal_geometry(w_dip, h_dip, cx, cy, card, ARC_R + CARD_W * 0.5, mid, id)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_wheel(
    p: &mut Painter,
    full: RectF,
    theme: &Theme,
    spec: BarStyleSpec,
    modal_rad: f32,
    panels: &mut [Box<dyn Panel>],
    lens: &Lens,
    hovered: Option<usize>,
    active_modal: Option<usize>,
    kbd_focus: Option<usize>,
    modal_anim: f32,
    snow: Option<(SnowSpec, u64)>,
) -> WheelFrame {
    let n = panels.len();
    let (cx, cy) = wheel_center(full.w, full.h);
    let dark = theme.text.0 > 128;
    let rim_white = Rgba(0xFF, 0xFF, 0xFF, spec.rim_alpha.max(if dark { 0x24 } else { 0x55 }));
    let base_fill = pill_base(theme, 0xD8);

    if n == 0 {
        let box_r = RectF { x: cx - 170.0, y: cy - 50.0, w: 340.0, h: 110.0 };
        p.round_rect(box_r, modal_rad, base_fill);
        p.round_rect_stroke(box_r, modal_rad, 1.0, rim_white);
        p.text(tr("Enable widgets in Settings → Sidebar & Live"), box_r.inset(16.0), &TextStyle { size: 12.5, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
        let (_, set_r, cls_r) = controls_rects(full.w, full.h);
        draw_rim_btns(p, set_r, cls_r, base_fill, rim_white, theme);
        return WheelFrame { ctrl_glass: (RectF::default(), 0.0), modal: None, modal_glass: None, bridge: None, modal_hits: Vec::new() };
    }

    let focus_idx = hovered.or(kbd_focus).or(active_modal);
    let active_pnl = focus_idx.and_then(|i| panels.get(i));
    let hub_accent = active_pnl.map_or(theme.accent, |pnl| pnl.wheel_summary().map_or_else(|| default_accent(pnl.id()), |s| s.accent));

    // Double-ring glass Hub Orb matching Option A.
    p.glow(cx, cy, OUTER_R * 1.25, Rgba(hub_accent.0, hub_accent.1, hub_accent.2, 0x24));
    p.circle(cx, cy, OUTER_R, Rgba(base_fill.0, base_fill.1, base_fill.2, 0xB8));
    p.round_rect_stroke(RectF { x: cx - OUTER_R, y: cy - OUTER_R, w: OUTER_R * 2.0, h: OUTER_R * 2.0 }, OUTER_R, 1.2, rim_white);
    p.circle(cx, cy, HUB_R, base_fill);
    p.round_rect_stroke(RectF { x: cx - HUB_R, y: cy - HUB_R, w: HUB_R * 2.0, h: HUB_R * 2.0 }, HUB_R, 2.0, Rgba(hub_accent.0, hub_accent.1, hub_accent.2, 0xCC));

    let hub_icon = active_pnl.map_or('\u{E823}', |pnl| pnl.id().glyph());
    let hub_title = active_pnl.map_or_else(|| "Valtro".to_string(), |pnl| tr(pnl.id().title()).to_string());
    p.icon(hub_icon, RectF { x: cx - 20.0, y: cy - 58.0, w: 40.0, h: 30.0 }, 24.0, hub_accent);
    p.text(&hub_title, RectF { x: cx - HUB_R + 12.0, y: cy - 24.0, w: HUB_R * 2.0 - 24.0, h: 20.0 }, &TextStyle { size: 12.5, weight: 600, color: theme.subtext, align: Align::Center, ellipsis: true, ..TextStyle::default() });
    let (time_txt, _) = crate::taskbar::clock::clock_text();
    let hm = time_txt.split_once(' ').map_or(time_txt.as_str(), |(t, _)| t);
    p.text(hm, RectF { x: cx - 64.0, y: cy + 2.0, w: 128.0, h: 38.0 }, &TextStyle { size: 30.0, weight: 700, color: theme.text, align: Align::Center, mono: true, ..TextStyle::default() });

    let (_, set_r, cls_r) = controls_rects(full.w, full.h);
    draw_rim_btns(p, set_r, cls_r, base_fill, rim_white, theme);

    // 6 crisp rounded Bento cards along the bottom arc (zero overlap).
    let mut order: Vec<usize> = (0..n).filter(|&i| Some(i) != focus_idx).collect();
    if let Some(f) = focus_idx.filter(|&i| i < n) { order.push(f); }
    for i in order {
        let pnl = &panels[i];
        let id = pnl.id();
        let zoom = lens.scale(i as f32 * WHEEL_SLOT, WHEEL_SLOT);
        let is_kbd = kbd_focus == Some(i);
        let zt = ((zoom - 1.0) / GROWTH).clamp(0.0, 1.0).max(if active_modal == Some(i) || is_kbd { 0.6 } else { 0.0 });
        let (hi, lo) = wedge_angles(i, n);
        let r_base = card_rect(cx, cy, (hi + lo) * 0.5, zoom);
        let summary = pnl.wheel_summary();
        let val = summary.as_ref().map_or_else(|| tr(short_label(id)).into(), |s| s.value.clone());
        let val_st = TextStyle { size: 12.5, weight: 700, color: theme.text, align: Align::Center, ellipsis: true, ..TextStyle::default() };
        let need_w = (p.text_width(&val, &val_st).ceil() + 18.0).clamp(r_base.w, 114.0);
        let r = RectF { x: r_base.x - (need_w - r_base.w) * 0.5, w: need_w, ..r_base };
        let accent = summary.as_ref().map_or_else(|| default_accent(id), |s| s.accent);
        let fill = blend(base_fill, accent, 0.10 + 0.18 * zt, (base_fill.3 as f32 + (255 - base_fill.3) as f32 * 0.16 * zt) as u8);
        p.round_rect(r, CARD_R, fill);
        let stroke_c = if is_kbd { theme.text } else if zt > 0.25 { Rgba(accent.0, accent.1, accent.2, (0x85 as f32 + 0x7A as f32 * zt) as u8) } else { rim_white };
        p.round_rect_stroke(r, CARD_R, if is_kbd || zt > 0.25 { 1.8 } else { 1.0 }, stroke_c);

        p.icon(id.glyph(), RectF { x: r.x, y: r.y + 8.0, w: r.w, h: 22.0 }, 17.0, accent);
        p.text(&val, RectF { x: r.x + 6.0, y: r.y + 31.0, w: r.w - 12.0, h: 18.0 }, &val_st);
        p.text(tr(short_label(id)), RectF { x: r.x + 6.0, y: r.y + 50.0, w: r.w - 12.0, h: 16.0 }, &TextStyle { size: 11.0, weight: 500, color: theme.subtext, align: Align::Center, ellipsis: true, ..TextStyle::default() });

        if kbd_focus.is_some() && i < 9 {
            p.circle(r.x + r.w - 10.0, r.y + 10.0, 8.0, if is_kbd { theme.accent } else { Rgba(0, 0, 0, 0x99) });
            p.text(&format!("{}", i + 1), RectF { x: r.x + r.w - 18.0, y: r.y + 2.0, w: 16.0, h: 16.0 }, &TextStyle { size: 11.0, weight: 700, color: Rgba(0xFF, 0xFF, 0xFF, 0xFF), align: Align::Center, mono: true, ..TextStyle::default() });
        }
    }

    if let Some(idx) = active_modal.filter(|&i| i < n) {
        let pnl = &mut panels[idx];
        let accent = pnl.wheel_summary().map_or_else(|| default_accent(pnl.id()), |s| s.accent);
        let (hi, lo) = wedge_angles(idx, n);
        let mid = (hi + lo) * 0.5;
        let zoom = lens.scale(idx as f32 * WHEEL_SLOT, WHEEL_SLOT);
        let card = card_rect(cx, cy, mid, zoom);
        let geo = compute_modal_geometry(full.w, full.h, cx, cy, card, ARC_R + CARD_W * 0.5, mid, pnl.id());
        let (modal_glass, modal_hits) = draw_connector_and_modal(p, theme, spec, modal_rad, &geo, accent, modal_anim, pnl, snow);
        return WheelFrame { ctrl_glass: (RectF::default(), 0.0), modal: Some(geo.modal), modal_glass, bridge: Some(geo.bridge), modal_hits };
    }
    WheelFrame { ctrl_glass: (RectF::default(), 0.0), modal: None, modal_glass: None, bridge: None, modal_hits: Vec::new() }
}

fn draw_rim_btns(p: &mut Painter, set_r: RectF, cls_r: RectF, fill: Rgba, rim: Rgba, theme: &Theme) {
    for (r, glyph) in [(set_r, '\u{E713}'), (cls_r, '\u{E711}')] {
        p.circle(r.x + r.w * 0.5, r.y + r.h * 0.5, r.w * 0.5, fill);
        p.round_rect_stroke(r, r.w * 0.5, 1.0, rim);
        p.icon(glyph, r, 13.0, theme.text);
    }
}
