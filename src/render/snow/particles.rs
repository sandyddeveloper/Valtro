//! Preset particle kinematics and Direct2D rendering for `WinterSnow`.

use windows::Foundation::Numerics::Vector2;

use crate::config::{AmbientEffect, Rgba};
use crate::layout::RectF;
use crate::ui::painter::Painter;

use super::{SnowSpec, drift};

#[derive(Clone, Copy, Debug)]
pub(super) struct Particle {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub a: u8,
    pub tint: Rgba,
    pub vx: f32,
    pub vy: f32,
    pub angle: f32,
}

fn hash01(seed: usize, salt: usize) -> f32 {
    let mut x = (seed as u32).wrapping_mul(0x9E37_79B9) ^ (salt as u32).wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    (x & 0xFFFF) as f32 / 65535.0
}

#[inline]
fn stratified01(i: usize) -> f32 {
    ((i as f32) * 0.618_034).fract()
}

fn envelope(phase: f32, head: f32, tail: f32) -> f32 {
    let in_k = (phase / head.max(0.01)).clamp(0.0, 1.0);
    let out_k = ((1.0 - phase) / tail.max(0.01)).clamp(0.0, 1.0);
    in_k.min(out_k)
}

pub(super) fn count_for(r: RectF, effect: AmbientEffect, density: f32, layer_back: bool) -> usize {
    let base = match effect {
        AmbientEffect::Blizzard => 42,
        AmbientEffect::Rain => 38,
        AmbientEffect::FrostOnly => 16,
        AmbientEffect::Embers => 30,
        AmbientEffect::Blossoms => 22,
        AmbientEffect::Confetti => 28,
        AmbientEffect::Snowfall | AmbientEffect::Auto => 28,
    };
    let area_scale = (r.w / 320.0).clamp(0.45, 2.2) * density;
    let total = ((base as f32 * area_scale).round() as usize).clamp(8, 100);
    if layer_back { (total * 2) / 3 } else { (total / 3).max(4) }
}

pub(super) fn particle_at(i: usize, r: RectF, spec: SnowSpec, t: f32) -> Particle {
    let u0 = stratified01(i + 1);
    let u1 = hash01(i, 2);
    let u2 = hash01(i, 3);
    let u3 = hash01(i, 4);

    match spec.effect {
        AmbientEffect::FrostOnly => {
            let phase = (t * (0.42 + 0.52 * u2) + u3 * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let a = (20.0 + 100.0 * phase * phase) as u8;
            let near_edge = if u1 < 0.78 { u2 * 0.30 } else { u2 };
            Particle {
                x: r.x + 8.0 + u0 * (r.w - 16.0).max(4.0),
                y: r.y + 3.0 + near_edge * (r.h - 6.0).max(2.0),
                r: 0.48 + 0.52 * u2,
                a,
                tint: Rgba(0xEC, 0xF7, 0xFF, a),
                vx: 0.0,
                vy: 0.0,
                angle: 0.0,
            }
        }
        AmbientEffect::Embers => {
            let speed = 0.20 + 0.24 * u2;
            let phase = (t * speed + u1).fract();
            let sway = (t * (1.3 + u3) + u0 * std::f32::consts::TAU).sin() * (3.5 + 4.5 * u3)
                + (t * 2.1 + u2 * std::f32::consts::TAU).cos() * 1.8
                + spec.wind * 22.0 * phase;
            let pad = 8.0;
            let span = (r.w - 2.0 * pad).max(4.0);
            let mut x = r.x + pad + (u0 * span + sway).rem_euclid(span);
            if x.is_nan() { x = r.x + pad; }
            let y = r.y + (r.h - 2.0) - phase * (r.h - 3.0).max(2.0);
            let env = envelope(phase, 0.14, 0.28);
            let a = (48.0 + 155.0 * env * (0.55 + 0.45 * u2)) as u8;
            let col = match i % 3 {
                0 => Rgba(0xFF, 0xD8, 0x7A, a),
                1 => Rgba(0xFF, 0x84, 0x2E, a),
                _ => Rgba(0xFF, 0x54, 0x1E, a),
            };
            Particle { x, y, r: 0.55 + 0.65 * u2, a, tint: col, vx: spec.wind * 14.0, vy: -4.2, angle: 0.0 }
        }
        AmbientEffect::Blossoms => {
            let speed = 0.14 + 0.16 * u2;
            let phase = (t * speed + u1).fract();
            let wind_px = (spec.wind + 0.28) * 38.0;
            let sway = (t * (0.95 + 0.75 * u3) + u0 * std::f32::consts::TAU).sin() * 7.5 + wind_px * phase;
            let span = (r.w - 12.0).max(4.0);
            let mut x = r.x + 6.0 + (u0 * span + sway).rem_euclid(span);
            if x.is_nan() { x = r.x + 6.0; }
            let y = r.y + 1.5 + phase * (r.h - 3.0).max(2.0);
            let env = envelope(phase, 0.14, 0.26);
            let a = (52.0 + 120.0 * (0.5 + 0.5 * u2) * env) as u8;
            let col = match i % 3 {
                0 => Rgba(0xFF, 0xDC, 0xEB, a),
                1 => Rgba(0xFF, 0xB8, 0xD6, a),
                _ => Rgba(0xF6, 0x98, 0xC0, a),
            };
            let spin = t * (1.2 + 1.6 * u3) * if i % 2 == 0 { 1.0 } else { -1.0 } + u0 * std::f32::consts::TAU;
            Particle { x, y, r: 0.80 + 0.65 * u2, a, tint: col, vx: wind_px, vy: 14.0, angle: spin }
        }
        AmbientEffect::Rain => {
            let speed = 1.25 + 0.85 * u2;
            let phase = (t * speed + u1).fract();
            let wind_eff = spec.wind + 0.24;
            let pad = 8.0;
            let span = (r.w - 2.0 * pad).max(4.0);
            let mut x = r.x + pad + (u0 * span + wind_eff * 18.0 * phase).rem_euclid(span);
            if x.is_nan() { x = r.x + pad; }
            let y = r.y + 1.0 + phase * (r.h - 2.0).max(2.0);
            let env = envelope(phase, 0.12, 0.18);
            let a = (44.0 + 110.0 * (0.4 + 0.6 * u3) * env) as u8;
            Particle { x, y, r: 0.55 + 0.45 * u2, a, tint: Rgba(0xD2, 0xEC, 0xFF, a), vx: wind_eff * 9.5, vy: 6.5, angle: 0.0 }
        }
        AmbientEffect::Confetti => {
            let speed = 0.18 + 0.22 * u2;
            let phase = (t * speed + u1).fract();
            let sway = (t * (1.4 + u3) + u0 * std::f32::consts::TAU).sin() * 6.5 + spec.wind * 28.0 * phase;
            let span = (r.w - 14.0).max(4.0);
            let mut x = r.x + 7.0 + (u0 * span + sway).rem_euclid(span);
            if x.is_nan() { x = r.x + 7.0; }
            let y = r.y + 1.5 + phase * (r.h - 3.0).max(2.0);
            let a = (68.0 + 165.0 * (0.45 + 0.55 * u2) * envelope(phase, 0.12, 0.24)) as u8;
            let col = [Rgba(0xFF, 0xD7, 0x5E, a), Rgba(0xFF, 0x6B, 0x35, a), Rgba(0x38, 0xBD, 0xF8, a), Rgba(0xFF, 0xF3, 0xC4, a)][i % 4];
            let spin = t * (2.2 + 2.0 * u3) * if i % 2 == 0 { 1.0 } else { -1.0 } + u0 * std::f32::consts::TAU;
            Particle { x, y, r: 0.90 + 0.60 * u2, a, tint: col, vx: spec.wind * 12.0, vy: 8.0, angle: spin }
        }
        AmbientEffect::Snowfall | AmbientEffect::Blizzard | AmbientEffect::Auto => {
            let blizzard = spec.effect == AmbientEffect::Blizzard;
            let gust = if blizzard { 0.85 + 0.24 * (t * 0.65).sin() } else { 0.0 };
            let wind_eff = spec.wind + gust;
            let mult = if blizzard { 2.2 } else { 1.0 };
            let speed = (0.16 + 0.20 * u2) * mult;
            let phase = (t * speed + u1).fract();
            let sway = (t * (0.85 + 0.75 * u3) * mult + u0 * std::f32::consts::TAU).sin() * (3.0 + 4.0 * u3) + wind_eff * 34.0 * phase;
            let pad = 8.0;
            let span = (r.w - 2.0 * pad).max(4.0);
            let mut x = r.x + pad + (u0 * span + sway).rem_euclid(span);
            if x.is_nan() { x = r.x + pad; }
            let y = r.y + 1.5 + phase * (r.h - 3.0).max(2.0);
            let env = envelope(phase, 0.14, 0.26);
            let a = (36.0 + 100.0 * u2 * env) as u8;
            let radius = if blizzard { 0.52 + 0.60 * u2 } else { 0.58 + 0.68 * u2 };
            Particle { x, y, r: radius, a, tint: Rgba(0xF6, 0xFA, 0xFF, a), vx: wind_eff * 7.5, vy: if blizzard { 4.2 } else { 0.0 }, angle: 0.0 }
        }
    }
}

fn draw_petal(p: &mut Painter, x: f32, y: f32, r: f32, angle: f32, col: Rgba) {
    p.fill_rotated_ellipse(x, y, r * 1.45, r * 0.72, angle, col);
    let hl = Rgba(0xFF, 0xF4, 0xF8, (col.3 as f32 * 0.45) as u8);
    p.fill_rotated_ellipse(x, y, r * 0.90, r * 0.40, angle + 0.28, hl);
}

fn draw_glint(p: &mut Painter, x: f32, y: f32, arm: f32, col: Rgba) {
    p.line(Vector2 { x: x - arm, y }, Vector2 { x: x + arm, y }, 0.6, col);
    p.line(Vector2 { x, y: y - arm }, Vector2 { x, y: y + arm }, 0.6, col);
}

pub(super) fn paint_layer(p: &mut Painter, r: RectF, spec: SnowSpec, density: f32, t: f32, layer_back: bool) {
    let n = count_for(r, spec.effect, density, layer_back);
    let idx_offset = if layer_back { 0 } else { 120 };
    for i in 0..n {
        let f = particle_at(i + idx_offset, r, spec, t);
        let alpha = if layer_back { f.a } else { (f.a as f32 * 0.52) as u8 };
        if alpha < 8 { continue; }
        let col = Rgba(f.tint.0, f.tint.1, f.tint.2, alpha);
        match spec.effect {
            AmbientEffect::Blizzard => {
                if f.r >= 0.80 {
                    let tail = Vector2 { x: (f.x - f.vx * 0.36).clamp(r.x + 2.0, r.x + r.w - 2.0), y: (f.y - f.vy * 0.36).max(r.y + 1.0) };
                    p.line(tail, Vector2 { x: f.x, y: f.y }, 0.70, Rgba(col.0, col.1, col.2, alpha / 2));
                }
                p.circle(f.x, f.y, if layer_back { f.r } else { f.r * 0.65 }, col);
            }
            AmbientEffect::Rain => {
                if !layer_back && i % 4 == 0 {
                    let bead = (f.r * 1.45).min(1.65);
                    p.circle(f.x, f.y, bead, Rgba(0xA8, 0xDA, 0xFF, (alpha / 2).max(18)));
                    p.circle(f.x - bead * 0.3, f.y - bead * 0.3, 0.35, Rgba(0xFF, 0xFF, 0xFF, alpha));
                } else {
                    let tail = Vector2 { x: (f.x - f.vx * 0.45).clamp(r.x + 2.0, r.x + r.w - 2.0), y: (f.y - f.vy * 0.75).max(r.y + 1.0) };
                    p.line(tail, Vector2 { x: f.x, y: f.y }, 0.68, Rgba(0xBA, 0xE2, 0xFF, (alpha as f32 * 0.72) as u8));
                    p.circle(f.x, f.y, 0.45, Rgba(0xF2, 0xFA, 0xFF, alpha));
                }
            }
            AmbientEffect::Blossoms | AmbientEffect::Confetti => {
                let rad = if layer_back { f.r } else { f.r * 0.72 };
                draw_petal(p, f.x, f.y, rad, f.angle, col);
            }
            AmbientEffect::Embers => {
                let rad = if layer_back { f.r } else { f.r * 0.78 };
                let tail = Vector2 { x: (f.x - f.vx * 0.25).clamp(r.x + 2.0, r.x + r.w - 2.0), y: (f.y - f.vy * 0.45).min(r.y + r.h - 1.5) };
                p.line(tail, Vector2 { x: f.x, y: f.y }, 0.75, Rgba(0xFF, 0x6A, 0x20, alpha / 2));
                p.circle(f.x, f.y, rad * 1.85, Rgba(0xFF, 0x60, 0x18, alpha / 3));
                p.circle(f.x, f.y, rad, col);
            }
            _ => {
                let rad = if layer_back { f.r } else { f.r * 0.62 };
                p.circle(f.x, f.y, rad, col);
            }
        }
    }
}

/// Delicate sky snow, petals, and glints falling in `canvas` above the outer drift ridge.
pub(super) fn paint_outer_sparkles(p: &mut Painter, canvas: RectF, peek: f32, spec: SnowSpec, t: f32) {
        let base_n = match spec.effect {
            AmbientEffect::Blizzard | AmbientEffect::Rain => 13.0,
            AmbientEffect::FrostOnly => 26.0,
            _ => 18.0,
        };
        let n = ((canvas.w / base_n * spec.density.clamp(0.4, 2.0)).round() as usize).clamp(5, 36);
        let body = RectF { x: canvas.x, y: canvas.y, w: canvas.w, h: peek };
        for i in 0..n {
            let u0 = stratified01(i + 503);
            let u1 = hash01(i + 500, 2);
            let u2 = hash01(i + 500, 3);
            let u3 = hash01(i + 500, 4);
            let blizzard = spec.effect == AmbientEffect::Blizzard;
            let rain = spec.effect == AmbientEffect::Rain;
            let wind_eff = if blizzard { spec.wind + 0.85 } else if rain { spec.wind + 0.24 } else { spec.wind };
            let speed = match spec.effect {
                AmbientEffect::Rain => 1.15 + 0.75 * u2,
                AmbientEffect::Blizzard => 0.52 + 0.32 * u2,
                AmbientEffect::FrostOnly => 0.25 + 0.22 * u2,
                _ => 0.20 + 0.18 * u2,
            };
            let phase = (t * speed + u1).fract();
            let sway = if rain { wind_eff * 12.0 * phase } else { (t * 1.15 + u0 * std::f32::consts::TAU).sin() * 3.0 + wind_eff * 16.0 * phase };
            let span = (canvas.w - 22.0).max(8.0);
            let x = canvas.x + 11.0 + (u0 * span + sway).rem_euclid(span);
            let land_y = drift::surface_y_at(x, body, peek, spec, t);

            if rain {
                paint_rain_drop(p, canvas, x, land_y, phase, wind_eff, u2);
                continue;
            }
        if spec.effect == AmbientEffect::FrostOnly {
            let twinkle = (t * (1.1 + 0.9 * u2) + u3 * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let a = (28.0 + 135.0 * twinkle * twinkle) as u8;
            draw_glint(p, x, (land_y - 0.6 - u3 * 1.4).max(canvas.y + 0.8), 0.7 + 0.65 * twinkle, Rgba(0xF0, 0xFA, 0xFF, a));
            continue;
        }
        let start_y = canvas.y + 0.6;
        let y = start_y + phase * ((land_y + 0.2).max(start_y + 1.0) - start_y);
        let a = (52.0 + 155.0 * (0.45 + 0.55 * u2) * envelope(phase, 0.16, 0.22)) as u8;
        if spec.effect == AmbientEffect::Blossoms {
            let col = if i % 2 == 0 { Rgba(0xFF, 0xD2, 0xE6, a) } else { Rgba(0xFF, 0xB2, 0xD2, a) };
            draw_petal(p, x, y, 0.72 + 0.56 * u2, t * (1.4 + u3) + u0 * std::f32::consts::TAU, col);
        } else {
            let (col, rad) = (Rgba(0xF8, 0xFC, 0xFF, a), 0.52 + 0.60 * u2);
            if blizzard && u2 > 0.45 {
                let tail = Vector2 { x: (x - wind_eff * 3.0).clamp(canvas.x + 2.0, canvas.x + canvas.w - 2.0), y: (y - 1.5).max(canvas.y + 0.5) };
                p.line(tail, Vector2 { x, y }, 0.65, Rgba(col.0, col.1, col.2, a / 2));
            }
            p.circle(x, y, rad, col);
            if !blizzard && i % 6 == 0 && u2 > 0.55 { draw_glint(p, x, y, rad * 1.55, Rgba(0xFF, 0xFF, 0xFF, (a as f32 * 0.72) as u8)); }
        }
    }
}

fn paint_rain_drop(p: &mut Painter, canvas: RectF, x: f32, land_y: f32, phase: f32, wind_eff: f32, u2: f32) {
    if phase <= 0.70 {
        let f = phase / 0.70;
        let y = (canvas.y + 0.5) + f * (land_y - (canvas.y + 0.5)).max(1.0);
        let a = (70.0 + 150.0 * envelope(f, 0.15, 0.10)) as u8;
        let tail = Vector2 { x: (x - wind_eff * 3.0).clamp(canvas.x + 2.0, canvas.x + canvas.w - 2.0), y: (y - 3.0).max(canvas.y + 0.4) };
        p.line(tail, Vector2 { x, y }, 0.75, Rgba(0xB8, 0xE2, 0xFF, a));
        p.circle(x, y, 0.45 + 0.25 * u2, Rgba(0xF0, 0xFA, 0xFF, a));
    } else {
        let su = ((phase - 0.70) / 0.30).clamp(0.0, 1.0);
        let a = ((1.0 - su) * 165.0) as u8;
        let col = Rgba(0xDC, 0xF2, 0xFF, a);
        let rx = 1.2 + su * 3.8;
        p.line(Vector2 { x: (x - rx).max(canvas.x + 2.0), y: land_y }, Vector2 { x: (x + rx).min(canvas.x + canvas.w - 2.0), y: land_y }, 0.65, col);
        let jump = (su * std::f32::consts::PI).sin() * 2.4;
        for dir in [-1.0, 1.0] { p.circle(x + dir * (0.6 + su * 2.2), (land_y - jump).max(canvas.y + 0.5), 0.45, col); }
    }
}
