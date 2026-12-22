//! Centered Half-Circle Radial Wheel with Taskbar `Lens` hover-zoom icon medallions,
//! Pill-matched left-side Settings & Big Close capsule, and connected node modals.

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

pub const DEFAULT_W: f32 = 1040.0;
pub const DEFAULT_H: f32 = 588.0;
pub const WHEEL_SLOT: f32 = 56.0;

const R_IN: f32 = 82.0;
const R_OUT: f32 = 178.0;
const HUB_R: f32 = 56.0;
const BADGE_BASE_R: f32 = 16.5;
const GAP_DEG: f32 = 4.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelCmd {
    Settings,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WheelHit {
    None,
    Hub,
    Wedge(usize),
    Cmd(WheelCmd),
}

#[derive(Clone, Debug)]
pub struct WheelFrame {
    pub ctrl_glass: (RectF, f32),
    pub modal: Option<RectF>,
    pub modal_glass: Option<(RectF, f32, f32)>,
    pub bridge: Option<RectF>,
    pub modal_hits: Vec<HitRegion>,
}

pub fn wheel_center(w_dip: f32, h_dip: f32) -> (f32, f32) {
    (w_dip * 0.5, (h_dip * 0.24).clamp(108.0, 148.0))
}

/// Compact left-side capsule near the wheel hub holding Settings (`⚙`) & Big Close (`✕`).
pub fn controls_rects(w_dip: f32, h_dip: f32) -> (RectF, RectF, RectF) {
    let (cx, cy) = wheel_center(w_dip, h_dip);
    let pill = RectF { x: cx - 166.0, y: cy - 84.0, w: 98.0, h: 42.0 };
    let settings = RectF { x: pill.x + 2.0, y: pill.y + 1.0, w: 38.0, h: 40.0 };
    let close = RectF { x: pill.x + 42.0, y: pill.y + 1.0, w: 54.0, h: 40.0 };
    (pill, settings, close)
}

fn arc_bounds(n: usize) -> (f32, f32) {
    match n {
        0 | 1 => (122.0, 58.0),
        2 => (148.0, 32.0),
        _ => (192.0, -12.0),
    }
}

pub fn wedge_angles(i: usize, n: usize) -> (f32, f32) {
    let (start_d, end_d) = arc_bounds(n);
    let sweep = (start_d - end_d - GAP_DEG * (n.saturating_sub(1)) as f32).max(16.0);
    let each = sweep / n.max(1) as f32;
    let hi = start_d - i as f32 * (each + GAP_DEG);
    (hi, hi - each)
}

fn norm_deg(dx: f32, dy: f32) -> f32 {
    let d = dy.atan2(dx).to_degrees();
    if d < -90.0 { d + 360.0 } else { d }
}

fn polar(cx: f32, cy: f32, r: f32, deg: f32) -> Vector2 {
    let rad = deg * PI / 180.0;
    Vector2 { x: cx + r * rad.cos(), y: cy + r * rad.sin() }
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

fn rounded_sector(cx: f32, cy: f32, r_in: f32, r_out: f32, a_hi: f32, a_lo: f32, cr: f32) -> Vec<Vector2> {
    let p_in = |a: f32| polar(cx, cy, r_in, a);
    let p_out = |a: f32| polar(cx, cy, r_out, a);
    let da_in = (cr / r_in.max(20.0)).to_degrees().min((a_hi - a_lo) * 0.3);
    let da_out = (cr / r_out.max(20.0)).to_degrees().min((a_hi - a_lo) * 0.3);
    let q = |out: &mut Vec<Vector2>, a: Vector2, c: Vector2, b: Vector2| {
        for s in 0..=4 {
            let (t, mt) = (s as f32 / 4.0, 1.0 - s as f32 / 4.0);
            out.push(Vector2 { x: mt * mt * a.x + 2.0 * mt * t * c.x + t * t * b.x, y: mt * mt * a.y + 2.0 * mt * t * c.y + t * t * b.y });
        }
    };
    let mut pts = Vec::with_capacity(64);
    for s in 0..=14 {
        pts.push(p_in((a_lo + da_in) + ((a_hi - da_in) - (a_lo + da_in)) * (s as f32 / 14.0)));
    }
    q(&mut pts, p_in(a_hi - da_in), p_in(a_hi), polar(cx, cy, r_in + cr, a_hi));
    q(&mut pts, polar(cx, cy, r_out - cr, a_hi), p_out(a_hi), p_out(a_hi - da_out));
    for s in 1..20 {
        pts.push(p_out((a_hi - da_out) - ((a_hi - da_out) - (a_lo + da_out)) * (s as f32 / 20.0)));
    }
    q(&mut pts, p_out(a_lo + da_out), p_out(a_lo), polar(cx, cy, r_out - cr, a_lo));
    q(&mut pts, polar(cx, cy, r_in + cr, a_lo), p_in(a_lo), p_in(a_lo + da_in));
    pts
}

pub fn lens_target_at(x: f32, y: f32, w_dip: f32, h_dip: f32, n: usize) -> Option<f32> {
    if n == 0 { return None; }
    let (cx, cy) = wheel_center(w_dip, h_dip);
    let (dx, dy) = (x - cx, y - cy);
    if !(HUB_R + 4.0..=R_OUT + 28.0).contains(&dx.hypot(dy)) { return None; }
    let (start_d, end_d) = arc_bounds(n);
    let deg = norm_deg(dx, dy);
    if deg > start_d + 10.0 || deg < end_d - 10.0 { return None; }
    let t = ((start_d - deg) / (start_d - end_d).max(1.0)).clamp(0.0, 1.0);
    Some(t * n.saturating_sub(1) as f32 * WHEEL_SLOT)
}

pub fn hit_at(x: f32, y: f32, w_dip: f32, h_dip: f32, n: usize, lens: &Lens) -> WheelHit {
    let (_, settings, close) = controls_rects(w_dip, h_dip);
    if settings.contains(x, y) { return WheelHit::Cmd(WheelCmd::Settings); }
    if close.contains(x, y) { return WheelHit::Cmd(WheelCmd::Close); }

    let (cx, cy) = wheel_center(w_dip, h_dip);
    let (dx, dy) = (x - cx, y - cy);
    let r = dx.hypot(dy);
    if r <= HUB_R { return WheelHit::Hub; }
    if n == 0 { return WheelHit::None; }

    let deg = norm_deg(dx, dy);
    for i in 0..n {
        let zoom = lens.scale(i as f32 * WHEEL_SLOT, WHEEL_SLOT);
        let zt = ((zoom - 1.0) / GROWTH).clamp(0.0, 1.0);
        let (hi, lo) = wedge_angles(i, n);
        let mid = (hi + lo) * 0.5;
        let badge = polar(cx, cy, R_IN + 9.0 + 5.0 * zt, mid);
        if (x - badge.x).hypot(y - badge.y) <= BADGE_BASE_R * zoom + 5.0 {
            return WheelHit::Wedge(i);
        }
        if deg <= hi + 1.5 && deg >= lo - 1.5 && r >= R_IN - 4.0 && r <= R_OUT + 15.0 * zt + 4.0 {
            return WheelHit::Wedge(i);
        }
    }
    WheelHit::None
}

pub fn modal_geometry_for(w_dip: f32, h_dip: f32, idx: usize, n: usize, id: PanelId) -> ModalGeometry {
    let (cx, cy) = wheel_center(w_dip, h_dip);
    let (hi, lo) = wedge_angles(idx, n);
    compute_modal_geometry(w_dip, h_dip, cx, cy, R_OUT + 6.0, (hi + lo) * 0.5, id)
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
    modal_anim: f32,
    snow: Option<(SnowSpec, u64)>,
) -> WheelFrame {
    let n = panels.len();
    let (cx, cy) = wheel_center(full.w, full.h);
    let dark = theme.text.0 > 128;
    let rim_white = Rgba(0xFF, 0xFF, 0xFF, spec.rim_alpha.max(if dark { 0x24 } else { 0x55 }));
    let base_fill = pill_base(theme, 0xD2);
    let sheen_c = if dark { Rgba(0xFF, 0xFF, 0xFF, 0xFF) } else { theme.text };

    // Left-side Settings + Big Close Pill right beside the wheel (backed by real Pill Composition glass).
    let (util_pill, set_r, cls_r) = controls_rects(full.w, full.h);
    let ctrl_rad = (util_pill.h / 2.0).min(modal_rad);
    if cfg!(test) { p.round_rect(util_pill, ctrl_rad, base_fill); }
    p.sheen(util_pill, ctrl_rad, sheen_c, spec.sheen_alpha.max(20));
    p.round_rect_stroke(util_pill, ctrl_rad, 1.0, rim_white);
    p.icon('\u{E713}', set_r, 15.0, theme.text);
    p.round_rect(RectF { x: util_pill.x + 40.5, y: util_pill.y + 10.0, w: 1.0, h: util_pill.h - 20.0 }, 0.5, Rgba(theme.subtext.0, theme.subtext.1, theme.subtext.2, 0x55));
    p.round_rect(cls_r.inset(4.0), 11.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x16));
    p.icon('\u{E711}', cls_r, 17.0, theme.text);

    if n == 0 {
        let box_r = RectF { x: cx - 170.0, y: cy - 50.0, w: 340.0, h: 110.0 };
        p.round_rect(box_r, modal_rad, base_fill);
        p.round_rect_stroke(box_r, modal_rad, 1.0, rim_white);
        p.text(tr("Enable widgets in Settings → Sidebar & Live"), box_r.inset(16.0), &TextStyle { size: 12.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
        return WheelFrame { ctrl_glass: (util_pill, ctrl_rad), modal: None, modal_glass: None, bridge: None, modal_hits: Vec::new() };
    }

    // Center Hub medallion matched to active Pill theme.
    let focus_idx = hovered.or(active_modal);
    p.glow(cx, cy, HUB_R * 1.32, Rgba(theme.accent.0, theme.accent.1, theme.accent.2, 0x24));
    p.circle(cx, cy, HUB_R, base_fill);
    p.round_rect_stroke(RectF { x: cx - HUB_R, y: cy - HUB_R, w: HUB_R * 2.0, h: HUB_R * 2.0 }, HUB_R, 1.0, rim_white);
    if let Some(pnl) = focus_idx.and_then(|i| panels.get(i)) {
        let accent = pnl.wheel_summary().map_or_else(|| default_accent(pnl.id()), |s| s.accent);
        p.icon(pnl.id().glyph(), RectF { x: cx - 20.0, y: cy - 30.0, w: 40.0, h: 28.0 }, 22.0, accent);
        p.text(tr(pnl.id().title()), RectF { x: cx - HUB_R + 8.0, y: cy + 4.0, w: HUB_R * 2.0 - 16.0, h: 18.0 }, &TextStyle { size: 10.5, weight: 700, color: theme.text, align: Align::Center, ellipsis: true, ..TextStyle::default() });
    } else {
        let now = chrono::Local::now().format("%I:%M").to_string();
        p.text(now.trim_start_matches('0'), RectF { x: cx - 50.0, y: cy - 22.0, w: 100.0, h: 26.0 }, &TextStyle { size: 21.0, weight: 700, color: theme.text, align: Align::Center, mono: true, ..TextStyle::default() });
        p.text(tr("Widgets"), RectF { x: cx - 44.0, y: cy + 12.0, w: 88.0, h: 15.0 }, &TextStyle { size: 10.0, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() });
    }

    // Half-circle curved sectors & floating Lens hover-zoom medallions.
    let mut order: Vec<usize> = (0..n).filter(|&i| Some(i) != focus_idx).collect();
    if let Some(f) = focus_idx.filter(|&i| i < n) { order.push(f); }
    for i in order {
        let pnl = &panels[i];
        let id = pnl.id();
        let zoom = lens.scale(i as f32 * WHEEL_SLOT, WHEEL_SLOT);
        let zt = ((zoom - 1.0) / GROWTH).clamp(0.0, 1.0).max(if active_modal == Some(i) { 0.45 } else { 0.0 });
        let (hi, lo) = wedge_angles(i, n);
        let mid = (hi + lo) * 0.5;
        let summary = pnl.wheel_summary();
        let accent = summary.as_ref().map_or_else(|| default_accent(id), |s| s.accent);
        let (r_in, r_out) = (R_IN - 2.0 * zt, R_OUT + 12.0 * zt);
        let poly = rounded_sector(cx, cy, r_in, r_out, hi, lo, 8.0);
        let (p_in, p_out) = (polar(cx, cy, r_in, mid), polar(cx, cy, r_out, mid));
        let top_c = blend(base_fill, accent, 0.14 + 0.18 * zt, (base_fill.3 as f32 + (255 - base_fill.3) as f32 * 0.35 * zt) as u8);
        let bot_c = blend(base_fill, accent, 0.28 + 0.24 * zt, (base_fill.3 as f32 + (255 - base_fill.3) as f32 * 0.55 * zt) as u8);
        p.fill_gradient_polygon(&poly, p_in, p_out, &[(0.0, top_c), (1.0, bot_c)]);
        p.stroke(&poly, 1.0 + 0.8 * zt, if zt > 0.3 { Rgba(accent.0, accent.1, accent.2, (0x75 as f32 + 0x8A as f32 * zt) as u8) } else { rim_white });

        let txt_c = polar(cx, cy, r_in + (r_out - r_in) * 0.62, mid);
        let val = summary.as_ref().map_or_else(|| tr(id.title()).into(), |s| s.value.clone());
        let det = summary.as_ref().map_or_else(|| tr("Widgets").into(), |s| s.detail.clone());
        let val_w = 90.0 + 6.0 * zt;
        let val_sz = (if val.chars().count() > 8 { 11.2 } else { 12.5 }) + 2.2 * zt;
        p.text(&val, RectF { x: txt_c.x - val_w / 2.0, y: txt_c.y - 16.0, w: val_w, h: 19.0 }, &TextStyle { size: val_sz, weight: 700, color: theme.text, align: Align::Center, ellipsis: true, ..TextStyle::default() });
        p.text(&det, RectF { x: txt_c.x - val_w / 2.0, y: txt_c.y + 4.0, w: val_w, h: 14.0 }, &TextStyle { size: 8.6 + 0.7 * zt, weight: 600, color: if zt > 0.4 { theme.text } else { theme.subtext }, align: Align::Center, ellipsis: true, ..TextStyle::default() });

        let b_pos = polar(cx, cy, R_IN + 9.0 + 5.0 * zt, mid);
        let br = BADGE_BASE_R * zoom;
        p.glow(b_pos.x, b_pos.y, br * 1.38, Rgba(accent.0, accent.1, accent.2, (0x24 as f32 + 0x4A as f32 * zt) as u8));
        p.circle(b_pos.x, b_pos.y, br, Rgba(0xFF, 0xFF, 0xFF, if zt > 0.2 { 0xFA } else { 0xEE }));
        p.round_rect_stroke(RectF { x: b_pos.x - br, y: b_pos.y - br, w: br * 2.0, h: br * 2.0 }, br, 1.3 + 0.5 * zt, Rgba(accent.0, accent.1, accent.2, (0x55 as f32 + 0x99 as f32 * zt) as u8));
        p.icon(id.glyph(), RectF { x: b_pos.x - br, y: b_pos.y - br, w: br * 2.0, h: br * 2.0 }, 14.0 * zoom, accent);
    }

    if let Some(idx) = active_modal.filter(|&i| i < n) {
        let pnl = &mut panels[idx];
        let accent = pnl.wheel_summary().map_or_else(|| default_accent(pnl.id()), |s| s.accent);
        let geo: ModalGeometry = modal_geometry_for(full.w, full.h, idx, n, pnl.id());
        let (modal_glass, modal_hits) = draw_connector_and_modal(p, theme, spec, modal_rad, &geo, accent, modal_anim, pnl, snow);
        return WheelFrame { ctrl_glass: (util_pill, ctrl_rad), modal: Some(geo.modal), modal_glass, bridge: Some(geo.bridge), modal_hits };
    }
    WheelFrame { ctrl_glass: (util_pill, ctrl_rad), modal: None, modal_glass: None, bridge: None, modal_hits: Vec::new() }
}
