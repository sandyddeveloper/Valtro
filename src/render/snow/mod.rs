//! Ambient seasonal weather overlay engine (`WinterSnow`) with 5 selectable
//! presets, idle drift accumulation, cursor melt zone, and outer-edge snow cap.

mod drift;
mod particles;
#[cfg(test)]
mod tests;

use std::sync::OnceLock;
use std::time::Instant;

use crate::config::{AmbientEffect, Rgba};
use crate::layout::RectF;
use crate::ui::painter::Painter;

pub const SNOW_CAP: Rgba = Rgba(0xF5, 0xFA, 0xFF, 0xF8);
const FROST_TOP_TINT: Rgba = Rgba(0xDF, 0xF1, 0xFF, 0x26);
const EMBER_BOTTOM_TINT: Rgba = Rgba(0xFF, 0x6A, 0x1A, 0x22);
const BLOSSOM_TOP_TINT: Rgba = Rgba(0xFF, 0xC6, 0xDE, 0x20);
const LIP_GLAZE: Rgba = Rgba(0xEC, 0xF6, 0xFF, 0x48);

/// Per-surface parameters controlling ambient particle preset, drift geometry,
/// wind velocity, hover melt position, and outer-edge cap overflow.
#[derive(Clone, Copy, Debug)]
pub struct SnowSpec {
    pub cap_h: f32,
    pub corner_r: f32,
    pub frost_corners: bool,
    pub density: f32,
    pub effect: AmbientEffect,
    pub wind: f32,
    pub hover_x: Option<f32>,
    pub accumulation: f32,
    /// When `true`, inner top cap is softened because `paint_outer_cap` draws outside the clip.
    pub outer_cap: bool,
}

impl Default for SnowSpec {
    fn default() -> Self {
        Self {
            cap_h: 7.2,
            corner_r: 18.0,
            frost_corners: true,
            density: 1.0,
            effect: AmbientEffect::Snowfall,
            wind: 0.0,
            hover_x: None,
            accumulation: 1.0,
            outer_cap: false,
        }
    }
}

/// Hardware-accelerated Direct2D ambient weather and outer snow-ridge renderer.
pub struct WinterSnow;

impl WinterSnow {
    /// Monotonic millisecond clock for smooth looping procedural animation.
    pub fn now_ms() -> u64 {
        static START: OnceLock<Instant> = OnceLock::new();
        START.get_or_init(Instant::now).elapsed().as_millis() as u64
    }

    /// Advances persistent snow accumulation while idle and softens slightly under sustained hover.
    pub fn step_accumulation(acc: &mut f32, active: bool, hovered: bool, dt_s: f32) {
        if !active {
            *acc = 0.55;
            return;
        }
        let dt = dt_s.clamp(0.0, 0.25);
        *acc = if hovered {
            if *acc > 0.90 {
                (*acc - dt * 0.14).max(0.90)
            } else {
                (*acc + dt * 0.015).min(1.55)
            }
        } else {
            (*acc + dt * 0.045).min(1.55)
        };
    }

    /// Vertical DIP peek height extending above the pill/dock top edge when `outer_cap` renders.
    pub fn outer_peek_dip(spec: SnowSpec) -> f32 {
        match spec.effect {
            AmbientEffect::Embers => 0.0,
            AmbientEffect::FrostOnly => (spec.cap_h * 0.55).max(3.5),
            _ => {
                let mult = 0.78 + 0.20 * (spec.accumulation - 1.0).clamp(-0.35, 0.65);
                (spec.cap_h * mult * spec.density.clamp(0.4, 2.0).powf(0.25)).clamp(4.5, 9.5)
            }
        }
    }

    /// Paints subtle top/bottom aura, crystalline corners, and depth-layer background particles.
    pub fn paint_back(p: &mut Painter, r: RectF, spec: SnowSpec, now_ms: u64) {
        if r.w < 18.0 || r.h < 10.0 {
            return;
        }
        let t = now_ms as f32 / 1000.0;
        let density = spec.density.clamp(0.3, 2.2);
        match spec.effect {
            AmbientEffect::Embers => {
                let aura_h = (r.h * 0.34).clamp(6.0, 26.0);
                p.fill_rect(RectF { x: r.x, y: r.y + r.h - aura_h, w: r.w, h: aura_h }, EMBER_BOTTOM_TINT);
            }
            AmbientEffect::Blossoms => {
                let aura_h = (r.h * 0.24).clamp(5.0, 18.0);
                p.fill_rect(RectF { x: r.x, y: r.y, w: r.w, h: aura_h }, BLOSSOM_TOP_TINT);
            }
            _ => {
                let sheen_h = (r.h * 0.24).clamp(4.0, 18.0);
                p.fill_rect(RectF { x: r.x, y: r.y, w: r.w, h: sheen_h }, FROST_TOP_TINT);
            }
        }
        if spec.frost_corners {
            drift::paint_corner_frost(p, r, spec, t);
        }
        particles::paint_layer(p, r, spec, density, t, true);
    }

    /// Paints the inner ridge (or subtle bezel glaze if `outer_cap` is on) + foreground particles.
    pub fn paint_cap(p: &mut Painter, r: RectF, spec: SnowSpec, now_ms: u64) {
        if r.w < 18.0 || r.h < 10.0 {
            return;
        }
        let t = now_ms as f32 / 1000.0;
        let density = spec.density.clamp(0.3, 2.2);
        if spec.effect == AmbientEffect::Embers {
            drift::paint_ember_bed(p, r, spec, t);
        } else if !spec.outer_cap {
            drift::paint_inner_drift(p, r, spec, t);
        } else {
            let lip = (r.w - spec.corner_r * 1.4).max(0.0);
            if lip > 8.0 {
                p.round_rect(
                    RectF { x: r.x + (r.w - lip) / 2.0, y: r.y, w: lip, h: 1.5 },
                    0.75,
                    LIP_GLAZE,
                );
            }
        }
        particles::paint_layer(p, r, spec, density, t, false);
    }

    /// Paints the unclipped snow/blossom ridge overflowing above the top border plus floating specks.
    pub fn paint_outer_cap(p: &mut Painter, canvas: RectF, spec: SnowSpec, now_ms: u64) {
        if canvas.w < 18.0 || spec.effect == AmbientEffect::Embers {
            return;
        }
        let t = now_ms as f32 / 1000.0;
        let peek = Self::outer_peek_dip(spec).min((canvas.h - 2.0).max(2.0));
        drift::paint_outer_ridge(p, canvas, peek, spec, t);
        particles::paint_outer_sparkles(p, canvas, peek, spec, t);
    }
}
