//! Preset particle kinematics and Direct2D rendering for `WinterSnow`.

use windows::Foundation::Numerics::Vector2;

use crate::config::{AmbientEffect, Rgba};
use crate::layout::RectF;
use crate::ui::painter::Painter;

use super::SnowSpec;

#[derive(Clone, Copy, Debug)]
pub(super) struct Particle {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub a: u8,
    pub tint: Rgba,
    pub vx: f32,
    pub vy: f32,
}

fn hash01(seed: usize, salt: usize) -> f32 {
    let mut x = (seed as u32).wrapping_mul(0x9E37_79B9) ^ (salt as u32).wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    (x & 0xFFFF) as f32 / 65535.0
}

pub(super) fn count_for(r: RectF, effect: AmbientEffect, density: f32, layer_back: bool) -> usize {
    let base = match effect {
        AmbientEffect::Blizzard => 48,
        AmbientEffect::FrostOnly => 16,
        AmbientEffect::Embers => 34,
        AmbientEffect::Blossoms => 26,
        AmbientEffect::Snowfall => 34,
    };
    let area_scale = (r.w / 320.0).clamp(0.45, 2.2) * density;
    let total = ((base as f32 * area_scale).round() as usize).clamp(8, 120);
    if layer_back { total / 2 } else { total - total / 2 }
}

pub(super) fn particle_at(i: usize, r: RectF, spec: SnowSpec, t: f32) -> Particle {
    let u0 = hash01(i, 1);
    let u1 = hash01(i, 2);
    let u2 = hash01(i, 3);
    let u3 = hash01(i, 4);

    match spec.effect {
        AmbientEffect::FrostOnly => {
            let phase = (t * (0.45 + 0.55 * u2) + u3 * 6.28).sin() * 0.5 + 0.5;
            let a = (28.0 + 135.0 * phase * phase) as u8;
            let near_edge = if u0 < 0.72 { u1 * 0.34 } else { u1 };
            Particle {
                x: r.x + 8.0 + u3 * (r.w - 16.0).max(4.0),
                y: r.y + 3.0 + near_edge * (r.h - 6.0).max(2.0),
                r: 0.9 + 1.4 * u2,
                a,
                tint: Rgba(0xE8, 0xF7, 0xFF, a),
                vx: 0.0,
                vy: 0.0,
            }
        }
        AmbientEffect::Embers => {
            let speed = 0.22 + 0.26 * u2;
            let phase = (t * speed + u1).fract();
            let sway = ((t * (1.2 + u3) + u0 * 6.28).sin() * (4.0 + 6.0 * u3)) + spec.wind * 20.0 * phase;
            let pad = 6.0;
            let span = (r.w - 2.0 * pad).max(4.0);
            let mut x = r.x + pad + (u0 * span + sway).rem_euclid(span);
            if x.is_nan() { x = r.x + pad; }
            let y = r.y + r.h - phase * (r.h + 4.0);
            let fade = (1.0 - phase).powf(0.55) * phase.min(0.18) / 0.18;
            let a = (70.0 + 165.0 * fade.clamp(0.0, 1.0)) as u8;
            let col = match i % 3 {
                0 => Rgba(0xFF, 0xC9, 0x66, a),
                1 => Rgba(0xFF, 0x7A, 0x26, a),
                _ => Rgba(0xFF, 0x4E, 0x1A, a),
            };
            Particle { x, y, r: 1.0 + 1.5 * u2, a, tint: col, vx: spec.wind * 18.0, vy: -8.0 }
        }
        AmbientEffect::Blossoms => {
            let speed = 0.16 + 0.18 * u2;
            let phase = (t * speed + u1).fract();
            let wind_px = (spec.wind + 0.30) * 42.0;
            let sway = (t * (0.9 + 0.8 * u3) + u0 * 6.28).sin() * 8.0 + wind_px * phase;
            let span = (r.w - 10.0).max(4.0);
            let x = r.x + 5.0 + (u0 * span + sway).rem_euclid(span);
            let y = r.y - 3.0 + phase * (r.h + 6.0);
            let edge = ((y - r.y) / r.h.max(1.0)).clamp(0.0, 1.0);
            let fade = (1.0 - (edge - 0.82).max(0.0) / 0.18).clamp(0.0, 1.0);
            let a = (85.0 + 135.0 * u2 * fade) as u8;
            let col = match i % 3 {
                0 => Rgba(0xFF, 0xB8, 0xD6, a),
                1 => Rgba(0xFF, 0xDF, 0xED, a),
                _ => Rgba(0xF6, 0x91, 0xBA, a),
            };
            Particle { x, y, r: 1.8 + 1.9 * u2, a, tint: col, vx: wind_px, vy: 18.0 }
        }
        AmbientEffect::Snowfall | AmbientEffect::Blizzard => {
            let blizzard = spec.effect == AmbientEffect::Blizzard;
            let mult = if blizzard { 2.35 } else { 1.0 };
            let wind_eff = if blizzard { spec.wind + 0.90 } else { spec.wind };
            let speed = (0.19 + 0.24 * u2) * mult;
            let phase = (t * speed + u1).fract();
            let sway = (t * (0.85 + 0.8 * u3) * mult + u0 * 6.28).sin() * (4.0 + 5.0 * u3) + wind_eff * 34.0 * phase;
            let pad = 6.0;
            let span = (r.w - 2.0 * pad).max(4.0);
            let x = r.x + pad + (u0 * span + sway).rem_euclid(span);
            let y = r.y - 2.0 + phase * (r.h + 4.0);
            let edge = ((y - r.y) / r.h.max(1.0)).clamp(0.0, 1.0);
            let fade = (1.0 - (edge - 0.82).max(0.0) / 0.18).clamp(0.0, 1.0);
            let a = (65.0 + 165.0 * u2 * fade) as u8;
            let radius = if blizzard { 0.9 + 1.5 * u2 } else { 1.0 + 1.8 * u2 };
            Particle { x, y, r: radius, a, tint: Rgba(0xF4, 0xF9, 0xFF, a), vx: wind_eff * 12.0, vy: if blizzard { 9.0 } else { 0.0 } }
        }
    }
}

pub(super) fn paint_layer(p: &mut Painter, r: RectF, spec: SnowSpec, density: f32, t: f32, layer_back: bool) {
    let n = count_for(r, spec.effect, density, layer_back);
    let idx_offset = if layer_back { 0 } else { 100 };
    for i in 0..n {
        let f = particle_at(i + idx_offset, r, spec, t);
        let alpha = if layer_back { (f.a as f32 * 0.58) as u8 } else { f.a };
        let col = Rgba(f.tint.0, f.tint.1, f.tint.2, alpha);
        match spec.effect {
            AmbientEffect::Blizzard if f.r >= 1.4 => {
                p.line(Vector2 { x: f.x, y: f.y }, Vector2 { x: f.x + f.vx * 0.45, y: f.y + f.vy * 0.45 }, 1.25, col);
            }
            AmbientEffect::Blossoms => {
                p.fill_ellipse(RectF { x: f.x - f.r * 1.15, y: f.y - f.r * 0.65, w: f.r * 2.3, h: f.r * 1.3 }, col);
            }
            _ => {
                if !layer_back && f.r > 2.2 {
                    p.fill_ellipse(
                        RectF { x: f.x - f.r * 1.55, y: f.y - f.r * 1.55, w: f.r * 3.1, h: f.r * 3.1 },
                        Rgba(col.0, col.1, col.2, alpha / 4),
                    );
                }
                p.fill_ellipse(RectF { x: f.x - f.r, y: f.y - f.r, w: f.r * 2.0, h: f.r * 2.0 }, col);
            }
        }
    }
}

/// Floating subtle specks rising just above the unclipped outer-edge cap ridge.
pub(super) fn paint_outer_sparkles(p: &mut Painter, canvas: RectF, peek: f32, spec: SnowSpec, t: f32) {
    let n = ((canvas.w / 26.0).round() as usize).clamp(4, 24);
    for i in 0..n {
        let u0 = hash01(i + 500, 1);
        let u1 = hash01(i + 500, 2);
        let u2 = hash01(i + 500, 3);
        let speed = if spec.effect == AmbientEffect::Blizzard { 0.48 } else { 0.22 } + 0.18 * u2;
        let phase = (t * speed + u1).fract();
        let sway = (t * 1.1 + u0 * 6.28).sin() * 3.5 + spec.wind * 18.0 * phase;
        let span = (canvas.w - 28.0).max(8.0);
        let x = canvas.x + 14.0 + (u0 * span + sway).rem_euclid(span);
        let y = (canvas.y + 1.0 + phase * (peek + 1.0)).min(canvas.y + peek + 1.5);
        let a = (70.0 + 140.0 * (1.0 - phase) * u2) as u8;
        let col = if spec.effect == AmbientEffect::Blossoms {
            Rgba(0xFF, 0xC6, 0xDE, a)
        } else {
            Rgba(0xF6, 0xFB, 0xFF, a)
        };
        let rad = 0.8 + 1.1 * u2;
        p.fill_ellipse(RectF { x: x - rad, y: y - rad, w: rad * 2.0, h: rad * 2.0 }, col);
    }
}
