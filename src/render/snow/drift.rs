//! Sculpted rounded-corner snow/blossom drift geometry, volumetric shading,
//! cursor melt attenuation, corner frost rime, and organic ember bed glow.

use std::f32::consts::PI;

use windows::Foundation::Numerics::Vector2;

use crate::config::{AmbientEffect, Rgba};
use crate::layout::RectF;
use crate::ui::painter::Painter;

use super::SnowSpec;

fn gradient_stops(effect: AmbientEffect) -> ([(f32, Rgba); 3], Rgba, Rgba) {
    match effect {
        AmbientEffect::Blossoms => (
            [
                (0.0, Rgba(0xFF, 0xF8, 0xFB, 0xF6)),
                (0.55, Rgba(0xFF, 0xDA, 0xEB, 0xEC)),
                (1.0, Rgba(0xF2, 0xA8, 0xCB, 0xE2)),
            ],
            Rgba(0xDA, 0x82, 0xAA, 0x58),
            Rgba(0xFF, 0xFC, 0xFE, 0xCC),
        ),
        AmbientEffect::FrostOnly => (
            [
                (0.0, Rgba(0xF4, 0xFA, 0xFF, 0xD2)),
                (0.60, Rgba(0xD4, 0xEA, 0xFE, 0xAE)),
                (1.0, Rgba(0xA6, 0xCD, 0xF0, 0x84)),
            ],
            Rgba(0x8C, 0xB8, 0xDF, 0x54),
            Rgba(0xFF, 0xFF, 0xFF, 0xA0),
        ),
        AmbientEffect::Rain => (
            [
                (0.0, Rgba(0xEC, 0xF8, 0xFF, 0xC6)),
                (0.45, Rgba(0x8A, 0xCA, 0xFF, 0x92)),
                (1.0, Rgba(0x3B, 0x7F, 0xCC, 0x72)),
            ],
            Rgba(0x5A, 0xA8, 0xEA, 0x62),
            Rgba(0xFF, 0xFF, 0xFF, 0xBA),
        ),
        _ => (
            [
                (0.0, Rgba(0xFA, 0xFD, 0xFF, 0xFC)),
                (0.58, Rgba(0xE8, 0xF2, 0xFC, 0xF6)),
                (1.0, Rgba(0xBE, 0xD6, 0xEF, 0xEC)),
            ],
            Rgba(0x96, 0xB4, 0xD4, 0x62),
            Rgba(0xFF, 0xFF, 0xFF, 0xCE),
        ),
    }
}

/// Evaluates pointer-hover warmth melt; `hover_x` is an offset from `r.x`.
fn melt_factor(x: f32, r: RectF, hover_x: Option<f32>) -> f32 {
    let Some(hx_off) = hover_x else { return 1.0 };
    if hx_off < -16.0 || hx_off > r.w + 16.0 {
        return 1.0;
    }
    let hx = r.x + hx_off;
    let radius = (r.w * 0.14).clamp(24.0, 56.0);
    let d = (x - hx) / radius;
    (1.0 - 0.78 * (-d * d * 1.4).exp()).clamp(0.22, 1.0)
}

/// Computes horizontal span `[left, right]` that wraps cleanly along curved corners.
pub(super) fn drift_span(r: RectF, corner_r: f32) -> (f32, f32, f32) {
    let rad = corner_r.min(r.w * 0.45).max(0.0);
    let inset = if rad <= 1.5 {
        2.0
    } else {
        let max_drop = (rad * 0.38).clamp(2.5, 6.2);
        let sq = (rad * rad - (rad - max_drop).powi(2)).max(0.0).sqrt();
        (rad - sq).clamp(2.0, (r.w * 0.16).max(2.0))
    };
    let left = r.x + inset;
    let right = (r.x + r.w - inset).max(left + 4.0);
    (left, right, rad)
}

/// Vertical downward drop along a rounded top corner of radius `rad` at `x`.
#[inline]
pub(super) fn corner_drop(x: f32, r: RectF, rad: f32) -> f32 {
    if rad <= 1.5 {
        return 0.0;
    }
    let d_edge = (x - r.x).min((r.x + r.w) - x).clamp(0.0, rad);
    let dx = rad - d_edge;
    rad - (rad * rad - dx * dx).max(0.0).sqrt()
}

fn height_at(u: f32, x: f32, r: RectF, spec: SnowSpec, cap_h: f32, t: f32) -> (f32, f32) {
    // Clamp sin >= 0.0 before powf: at u == 1.0, (PI as f32).sin() is -8.74e-8 which would yield NaN.
    let taper = (u * PI).sin().max(0.0).powf(0.55);
    let drift_shift = spec.wind * 0.45;
    let freq_scale = (r.w / 240.0).clamp(0.85, 2.8);
    let hill = 0.56
        + 0.16 * (u * 13.0 * freq_scale - drift_shift + t * 0.10).sin()
        + 0.13 * (u * 29.0 * freq_scale + drift_shift - t * 0.06).cos()
        + 0.09 * (u * 53.0 * freq_scale + 0.7).sin()
        + 0.06 * (u * 89.0 * freq_scale - 1.1).cos();
    let melt = melt_factor(x, r, spec.hover_x);
    let thickness = (cap_h * taper * hill.clamp(0.24, 1.05) * melt).max(0.0);
    (thickness, taper * melt)
}

pub(super) fn mode_scale_for(effect: AmbientEffect) -> f32 {
    match effect {
        AmbientEffect::FrostOnly => 0.42,
        AmbientEffect::Rain => 0.28,
        _ => 1.0,
    }
}

/// Returns the outer snow/water ridge surface Y coordinate at horizontal position `x` for landing particles.
pub(super) fn surface_y_at(x: f32, r: RectF, base_y: f32, spec: SnowSpec, t: f32) -> f32 {
    let (left, right, rad) = drift_span(r, spec.corner_r);
    if right <= left {
        return base_y;
    }
    let clamped_x = x.clamp(left, right);
    let u = (clamped_x - left) / (right - left);
    let acc_scale = spec.accumulation.clamp(0.55, 1.45) * spec.density.clamp(0.4, 2.0).powf(0.22);
    let cap_h = (spec.cap_h * acc_scale * mode_scale_for(spec.effect)).clamp(1.6, 7.8);
    let (thickness, _) = height_at(u, clamped_x, r, spec, cap_h, t);
    base_y + corner_drop(clamped_x, r, rad) - thickness
}

pub(super) fn drift_polygons(r: RectF, spec: SnowSpec, t: f32, upward: bool) -> (Vec<Vector2>, Vec<Vector2>, Vec<Vector2>) {
    let top_r = if spec.flat_top { 0.0 } else { spec.corner_r };
    let (left, right, rad) = drift_span(r, top_r);
    let span = right - left;
    let steps = ((span / 3.5).ceil() as usize).clamp(20, 180);
    let acc_scale = spec.accumulation.clamp(0.55, 1.45) * spec.density.clamp(0.4, 2.0).powf(0.22);
    let cap_h = (spec.cap_h * acc_scale * mode_scale_for(spec.effect)).clamp(1.6, 7.8);
    let base_y = if upward { r.y + r.h } else { r.y };
    let sign = if upward { -1.0 } else { 1.0 };

    let mut top = Vec::with_capacity(steps + 1);
    let mut bot = Vec::with_capacity(steps + 1);
    let mut crest = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let u = i as f32 / steps as f32;
        let x = left + span * u;
        let rim_y = base_y + corner_drop(x, r, rad);
        let (d, taper_melt) = height_at(u, x, r, spec, cap_h, t);
        let outer_y = rim_y + sign * d;
        let lap = if upward { 1.15 * (0.35 + 0.65 * taper_melt.clamp(0.0, 1.0)) } else { -0.4 };
        top.push(Vector2 { x, y: outer_y });
        bot.push(Vector2 { x, y: rim_y + lap });
        crest.push(Vector2 { x, y: outer_y - sign * (d * 0.16).min(0.6) });
    }
    let mut poly = Vec::with_capacity((steps + 1) * 2);
    poly.extend_from_slice(&top);
    poly.extend(bot.iter().rev().copied());
    (poly, top, crest)
}

fn draw_drift(p: &mut Painter, r: RectF, spec: SnowSpec, t: f32, upward: bool) {
    let (poly, top, crest) = drift_polygons(r, spec, t, upward);
    let (stops, rim_col, sheen_col) = gradient_stops(spec.effect);
    let min_y = poly.iter().map(|v| v.y).fold(f32::INFINITY, f32::min);
    let max_y = poly.iter().map(|v| v.y).fold(f32::NEG_INFINITY, f32::max);
    p.fill_gradient_polygon(
        &poly,
        Vector2 { x: r.x, y: if upward { min_y } else { max_y } },
        Vector2 { x: r.x, y: if upward { max_y } else { min_y } },
        &stops,
    );
    p.stroke(&top, 0.75, rim_col);
    p.stroke(&crest, 0.85, sheen_col);
}

pub(super) fn paint_inner_drift(p: &mut Painter, r: RectF, spec: SnowSpec, t: f32) {
    draw_drift(p, r, spec, t, false);
}

pub(super) fn paint_outer_ridge(p: &mut Painter, canvas: RectF, peek: f32, spec: SnowSpec, t: f32) {
    let body = RectF { x: canvas.x, y: canvas.y, w: canvas.w, h: peek };
    draw_drift(p, body, spec, t, true);
}

fn hash01(i: usize, salt: usize) -> f32 {
    let mut x = (i as u32).wrapping_mul(0x9E37_79B9) ^ (salt as u32).wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    (x & 0xFFFF) as f32 / 65535.0
}

pub(super) fn paint_ember_bed(p: &mut Painter, r: RectF, spec: SnowSpec, t: f32) {
    let inset = (spec.corner_r * 0.55).clamp(6.0, (r.w * 0.18).max(6.0));
    let span = (r.w - 2.0 * inset).max(4.0);
    let count = ((span / 14.0).round() as usize).clamp(5, 32);
    for i in 0..count {
        let u0 = hash01(i + 71, 1);
        let u1 = hash01(i + 71, 2);
        let u2 = hash01(i + 71, 3);
        let pulse = 0.40 + 0.60 * (t * (1.8 + 1.5 * u1) + u2 * std::f32::consts::TAU).sin();
        let x = r.x + inset + ((i as f32 + 0.15 + 0.7 * u0) / count as f32) * span;
        let y = r.y + r.h - 1.3 - 1.2 * u1;
        let halo_r = 2.2 + 1.8 * u2 * pulse;
        p.circle(x, y, halo_r, Rgba(0xFF, 0x58, 0x16, (18.0 + 42.0 * pulse) as u8));
        p.circle(x, y, 0.6 + 0.65 * pulse, Rgba(0xFF, 0xD6, 0x80, (55.0 + 135.0 * pulse) as u8));
    }
}

/// Delicate frosted glass ice-needles and corner haze inside the glass border (Antigravity signature).
pub(super) fn paint_corner_frost(p: &mut Painter, r: RectF, spec: SnowSpec, t: f32) {
    if matches!(spec.effect, AmbientEffect::Embers | AmbientEffect::Blossoms | AmbientEffect::Rain | AmbientEffect::Auto) {
        return;
    }
    let rad = spec.corner_r.min(r.h * 0.48).min(r.w * 0.45).max(8.0);
    let strong: f32 = match spec.effect {
        AmbientEffect::FrostOnly => 1.35,
        AmbientEffect::Blizzard => 1.15,
        _ => 0.90,
    };
    let patch_w = (rad * 2.25).clamp(22.0, (r.w * 0.25).max(22.0));
    let patch_h = (r.h * 0.85).clamp(16.0, 48.0);
    let mist_a = (26.0 * strong).min(46.0) as u8;
    let needle_base = (24.0 * strong).min(42.0);
    p.push_clip(r);
    for &side_left in &[true, false] {
        let corner_x = if side_left { r.x + patch_w * 0.14 } else { r.x + r.w - patch_w * 0.14 };
        let inward = if side_left { 1.0 } else { -1.0 };
        p.glow(corner_x + inward * 6.0, r.y + patch_h * 0.40, patch_w * 0.78, Rgba(0xDE, 0xEE, 0xFF, mist_a));
        for k in 0..18 {
            let u0 = hash01(k + if side_left { 101 } else { 211 }, 1);
            let u1 = hash01(k + if side_left { 101 } else { 211 }, 2);
            let u2 = hash01(k + if side_left { 101 } else { 211 }, 3);
            let u3 = hash01(k + if side_left { 101 } else { 211 }, 4);
            let dist = u0.powf(0.8) * patch_w * 0.85;
            let sx = (if side_left { r.x + 2.5 } else { r.x + r.w - 2.5 }) + inward * dist;
            let min_drop = corner_drop(sx, r, rad);
            let sy = r.y + min_drop + 2.0 + u1 * (patch_h - min_drop - 4.0).max(2.0);
            if sy >= r.y + r.h - 2.0 {
                continue;
            }
            let fade = (1.0 - dist / (patch_w * 0.90)).clamp(0.15, 1.0);
            let shimmer = 0.75 + 0.25 * (t * 0.7 + k as f32 * 1.1).sin();
            let a = (needle_base * fade * shimmer) as u8;
            let len = 3.2 + 5.4 * u2;
            let ang = (if side_left { 0.45 } else { PI - 0.45 }) + (u3 - 0.5) * 1.4;
            let tip = Vector2 { x: sx + ang.cos() * len, y: sy + ang.sin().abs() * len * 0.75 };
            p.line(Vector2 { x: sx, y: sy }, tip, 0.55, Rgba(0xEC, 0xF7, 0xFF, a));
            if k % 3 == 0 {
                let b_ang = ang + if k % 2 == 0 { 0.55 } else { -0.55 };
                let mid = Vector2 { x: (sx + tip.x) * 0.5, y: (sy + tip.y) * 0.5 };
                p.line(mid, Vector2 { x: mid.x + b_ang.cos() * (len * 0.45), y: mid.y + b_ang.sin().abs() * (len * 0.4) }, 0.45, Rgba(0xEC, 0xF7, 0xFF, a / 2));
            }
        }
    }
    p.pop_clip();
}
