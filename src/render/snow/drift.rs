//! Sculpted snow/blossom drift geometry, cursor melt attenuation, and corner frost.

use windows::Foundation::Numerics::Vector2;

use crate::config::{AmbientEffect, Rgba};
use crate::layout::RectF;
use crate::ui::painter::Painter;

use super::{SNOW_CAP, SnowSpec};

const SNOW_ICE_UNDER: Rgba = Rgba(0xD2, 0xEA, 0xFF, 0xB8);
const SNOW_RIDGE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
const FROST_SPARK: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xCC);
const FROST_CRYSTAL: Rgba = Rgba(0xD6, 0xEE, 0xFF, 0x80);
const BLOSSOM_PETAL_LINE: Rgba = Rgba(0xFF, 0xC2, 0xDC, 0x90);

fn palette(effect: AmbientEffect) -> (Rgba, Rgba, Rgba) {
    match effect {
        AmbientEffect::Blossoms => (
            Rgba(0xF4, 0x98, 0xBE, 0x9C),
            Rgba(0xFF, 0xD2, 0xE6, 0xE4),
            Rgba(0xFF, 0xEE, 0xF5, 0xF6),
        ),
        _ => (SNOW_ICE_UNDER, SNOW_CAP, SNOW_RIDGE),
    }
}

fn melt_factor(x: f32, r: RectF, hover_x: Option<f32>) -> f32 {
    let Some(hx) = hover_x else { return 1.0 };
    if hx < r.x - 16.0 || hx > r.x + r.w + 16.0 {
        return 1.0;
    }
    let radius = (r.w * 0.14).clamp(24.0, 56.0);
    let d = (x - hx) / radius;
    (1.0 - 0.78 * (-d * d * 1.4).exp()).clamp(0.22, 1.0)
}

pub(super) fn drift_polygons(r: RectF, spec: SnowSpec, t: f32, upward: bool) -> (Vec<Vector2>, Vec<Vector2>, Vec<Vector2>) {
    let inset = (spec.corner_r * 0.36).clamp(3.0, (r.w * 0.12).max(3.0));
    let left = r.x + inset;
    let right = (r.x + r.w - inset).max(left + 4.0);
    let span = right - left;
    let steps = ((span / 5.0).ceil() as usize).clamp(16, 120);
    let acc_scale = spec.accumulation.clamp(0.55, 1.60) * spec.density.clamp(0.4, 2.0).powf(0.25);
    let mode_scale = if spec.effect == AmbientEffect::FrostOnly { 0.48 } else { 1.0 };
    let cap_h = (spec.cap_h * acc_scale * mode_scale).clamp(2.6, 10.5);
    let base_y = if upward { r.y + r.h } else { r.y };
    let sign = if upward { -1.0 } else { 1.0 };

    let mut under = Vec::with_capacity(steps + 3);
    let mut main = Vec::with_capacity(steps + 3);
    let mut ridge = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let u = i as f32 / steps as f32;
        let x = left + span * u;
        let taper = (u * std::f32::consts::PI).sin().powf(0.42);
        let hill = 0.56
            + 0.24 * (u * 13.0 + t * 0.14).sin()
            + 0.14 * (u * 29.0 - t * 0.08).cos()
            + 0.06 * (u * 53.0).sin();
        let melt = melt_factor(x, r, spec.hover_x);
        let d = cap_h * taper * hill.clamp(0.24, 1.08) * melt;
        under.push(Vector2 { x, y: base_y + sign * (d + 1.3 * taper * melt) });
        main.push(Vector2 { x, y: base_y + sign * d });
        if i % 2 == 0 {
            ridge.push(Vector2 { x, y: base_y + sign * (d * 0.42 + 0.55 * melt) });
        }
    }
    let seam_y = if upward { base_y + 1.0 } else { base_y - 0.5 };
    under.push(Vector2 { x: right, y: seam_y });
    under.push(Vector2 { x: left, y: seam_y });
    main.push(Vector2 { x: right, y: seam_y });
    main.push(Vector2 { x: left, y: seam_y });
    (under, main, ridge)
}

pub(super) fn paint_inner_drift(p: &mut Painter, r: RectF, spec: SnowSpec, t: f32) {
    let (under_c, main_c, ridge_c) = palette(spec.effect);
    let (under, main, ridge) = drift_polygons(r, spec, t, false);
    p.fill_polygon(&under, under_c);
    p.fill_polygon(&main, main_c);
    for w in ridge.windows(2) {
        p.line(w[0], w[1], 1.25, ridge_c);
    }
}

pub(super) fn paint_outer_ridge(p: &mut Painter, canvas: RectF, peek: f32, spec: SnowSpec, t: f32) {
    let (under_c, main_c, ridge_c) = palette(spec.effect);
    let body = RectF { x: canvas.x, y: canvas.y, w: canvas.w, h: peek };
    let adj = SnowSpec { cap_h: peek, ..spec };
    let (under, main, ridge) = drift_polygons(body, adj, t, true);
    p.fill_polygon(&under, under_c);
    p.fill_polygon(&main, main_c);
    for w in ridge.windows(2) {
        p.line(w[0], w[1], 1.2, ridge_c);
    }
}

pub(super) fn paint_ember_bed(p: &mut Painter, r: RectF, spec: SnowSpec, t: f32) {
    let inset = (spec.corner_r * 0.4).clamp(4.0, 20.0);
    let steps = ((r.w / 18.0).round() as usize).clamp(4, 30);
    let span = (r.w - 2.0 * inset).max(4.0);
    for i in 0..steps {
        let u = (i as f32 + 0.5) / steps as f32;
        let pulse = 0.55 + 0.45 * (t * 2.4 + u * 11.0).sin();
        let a = (75.0 + 130.0 * pulse) as u8;
        let rad = 1.4 + 1.1 * pulse;
        let x = r.x + inset + u * span;
        let y = r.y + r.h - 2.2;
        p.fill_ellipse(RectF { x: x - rad, y: y - rad, w: rad * 2.0, h: rad * 2.0 }, Rgba(0xFF, 0x9C, 0x38, a));
    }
}

pub(super) fn paint_corner_frost(p: &mut Painter, r: RectF, spec: SnowSpec, t: f32) {
    let span = (spec.corner_r * 1.15).clamp(10.0, (r.w * 0.22).min(r.h * 0.55).max(10.0));
    let crystal = match spec.effect {
        AmbientEffect::Embers => return,
        AmbientEffect::Blossoms => BLOSSOM_PETAL_LINE,
        _ => FROST_CRYSTAL,
    };
    for &side_left in &[true, false] {
        let sx = if side_left { r.x + 2.0 } else { r.x + r.w - 2.0 };
        let dir = if side_left { 1.0 } else { -1.0 };
        for i in 0..6 {
            let f = i as f32 / 5.0;
            let len = span * (0.45 + 0.55 * ((i as f32 * 1.7 + 0.3).sin().abs()));
            let angle = 0.14 + f * 1.05;
            let dx = angle.cos() * len * dir;
            let dy = angle.sin() * len * 0.72;
            p.line(Vector2 { x: sx, y: r.y + 2.0 }, Vector2 { x: sx + dx, y: r.y + 2.0 + dy }, 0.9, crystal);
        }
        for k in 0..8 {
            let p0 = k as f32 / 7.0;
            let rad = 0.9 + ((k % 3) as f32) * 0.45;
            let twinkle = 0.6 + 0.4 * (t * 1.4 + k as f32 * 1.3).sin();
            let col = if spec.effect == AmbientEffect::Blossoms {
                Rgba(0xFF, 0xCE, 0xE2, (FROST_SPARK.3 as f32 * twinkle) as u8)
            } else {
                Rgba(FROST_SPARK.0, FROST_SPARK.1, FROST_SPARK.2, (FROST_SPARK.3 as f32 * twinkle) as u8)
            };
            let cx = sx + dir * (3.0 + p0 * span * 0.9);
            let cy = r.y + 2.5 + (1.0 - p0) * (1.0 - p0) * span * 0.45;
            p.fill_ellipse(RectF { x: cx - rad, y: cy - rad, w: rad * 2.0, h: rad * 2.0 }, col);
        }
    }
}
