//! Ambient seasonal weather overlay engine (`WinterSnow`) with 5 selectable
//! presets, idle drift accumulation, cursor melt zone, and outer-edge snow cap.

mod drift;
mod particles;
#[cfg(test)]
mod tests;

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Foundation::Numerics::Vector2;

use crate::config::{AmbientEffect, Rgba};
use crate::layout::RectF;
use crate::ui::painter::Painter;
use crate::widgets::sky::Sky;

pub const SNOW_CAP: Rgba = Rgba(0xF5, 0xFA, 0xFF, 0xF8);
const WEATHER_STALE: Duration = Duration::from_secs(20 * 60);

static LIVE_WEATHER: Mutex<Option<(AmbientEffect, Instant)>> = Mutex::new(None);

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
    /// When `true`, inner ridge is omitted because `paint_outer_cap` draws on the outer rim.
    pub outer_cap: bool,
    /// True when the top edge is flush against the screen bezel (hanging notch).
    pub flat_top: bool,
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
            flat_top: false,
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
            *acc = 0.65;
            return;
        }
        let dt = dt_s.clamp(0.0, 0.25);
        *acc = if hovered {
            if *acc > 0.90 {
                (*acc - dt * 0.14).max(0.90)
            } else {
                (*acc + dt * 0.015).min(1.50)
            }
        } else {
            (*acc + dt * 0.045).min(1.50)
        };
    }

    /// Maps a live sky condition, day/night flag, and temperature (°C) to an ambient preset.
    pub fn resolve_weather_effect(sky: Sky, is_day: bool, temp_c: f32) -> AmbientEffect {
        match sky {
            Sky::Snow => {
                if temp_c <= -4.0 { AmbientEffect::Blizzard } else { AmbientEffect::Snowfall }
            }
            Sky::Rain | Sky::Storm => AmbientEffect::Rain,
            Sky::Fog => AmbientEffect::FrostOnly,
            Sky::Clear if is_day => AmbientEffect::Blossoms,
            Sky::Clear | Sky::Partly | Sky::Cloudy => AmbientEffect::FrostOnly,
        }
    }

    /// Updates cached weather-driven effect from a fetched `weather::Report`.
    pub fn sync_weather(sky: Sky, is_day: bool, temp_c: f32) {
        let eff = Self::resolve_weather_effect(sky, is_day, temp_c);
        *LIVE_WEATHER.lock().unwrap_or_else(|e| e.into_inner()) = Some((eff, Instant::now()));
    }

    /// True if cached weather data is missing or older than 20 minutes.
    pub fn weather_needs_refresh() -> bool {
        LIVE_WEATHER
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_none_or(|(_, at)| at.elapsed() >= WEATHER_STALE)
    }

    /// Expands `AmbientEffect::Auto` into the live weather-matched preset (defaults to Snowfall).
    pub fn resolved(spec: SnowSpec) -> SnowSpec {
        if spec.effect != AmbientEffect::Auto {
            return spec;
        }
        let eff = LIVE_WEATHER
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .map_or(AmbientEffect::Snowfall, |(e, _)| e);
        SnowSpec { effect: eff, ..spec }
    }

    /// Vertical DIP peek height reserved above the pill/dock top rim when `outer_cap` renders.
    pub fn outer_peek_dip(spec: SnowSpec) -> f32 {
        let spec = Self::resolved(spec);
        match spec.effect {
            AmbientEffect::Embers => 0.0,
            AmbientEffect::FrostOnly => (spec.cap_h * 0.46).clamp(2.8, 4.0),
            AmbientEffect::Rain => (spec.cap_h * 0.72).clamp(4.4, 6.2),
            _ => {
                let mult = 0.88 + 0.16 * (spec.accumulation - 1.0).clamp(-0.35, 0.50);
                let dens = spec.density.clamp(0.4, 2.0).powf(0.22);
                (spec.cap_h * mult * dens + 2.2).clamp(6.2, 10.2)
            }
        }
    }

    /// Paints soft rounded gradient aura, crystalline corner sheen, and background particles.
    pub fn paint_back(p: &mut Painter, r: RectF, spec: SnowSpec, now_ms: u64) {
        if r.w < 18.0 || r.h < 10.0 {
            return;
        }
        let spec = Self::resolved(spec);
        let t = now_ms as f32 / 1000.0;
        let density = spec.density.clamp(0.3, 2.2);
        let rad = spec.corner_r.min(r.h / 2.0).min(r.w / 2.0).max(0.0);
        match spec.effect {
            AmbientEffect::Embers => {
                let aura_h = (r.h * 0.45).clamp(8.0, 32.0);
                let box_r = RectF { x: r.x, y: r.y + r.h - aura_h, w: r.w, h: aura_h };
                p.fill_gradient_round_rect(
                    r,
                    rad,
                    Vector2 { x: r.x, y: box_r.y + aura_h },
                    Vector2 { x: r.x, y: box_r.y },
                    &[(0.0, Rgba(0xFF, 0x62, 0x18, 0x2A)), (1.0, Rgba(0xFF, 0x62, 0x18, 0x00))],
                );
            }
            AmbientEffect::Blossoms => {
                let aura_h = (r.h * 0.34).clamp(7.0, 24.0);
                p.fill_gradient_round_rect(
                    r,
                    rad,
                    Vector2 { x: r.x, y: r.y },
                    Vector2 { x: r.x, y: r.y + aura_h },
                    &[(0.0, Rgba(0xFF, 0xC6, 0xDE, 0x24)), (1.0, Rgba(0xFF, 0xC6, 0xDE, 0x00))],
                );
            }
            AmbientEffect::Rain => {
                let mist_h = (r.h * 0.36).clamp(6.0, 24.0);
                p.fill_gradient_round_rect(
                    r,
                    rad,
                    Vector2 { x: r.x, y: r.y },
                    Vector2 { x: r.x, y: r.y + mist_h },
                    &[(0.0, Rgba(0x74, 0xC2, 0xFF, 0x22)), (1.0, Rgba(0x74, 0xC2, 0xFF, 0x00))],
                );
            }
            _ => {
                let sheen_h = (r.h * 0.32).clamp(6.0, 22.0);
                p.fill_gradient_round_rect(
                    r,
                    rad,
                    Vector2 { x: r.x, y: r.y },
                    Vector2 { x: r.x, y: r.y + sheen_h },
                    &[(0.0, Rgba(0xDC, 0xEF, 0xFF, 0x26)), (1.0, Rgba(0xDC, 0xEF, 0xFF, 0x00))],
                );
            }
        }
        if spec.frost_corners {
            drift::paint_corner_frost(p, r, spec, t);
        }
        particles::paint_layer(p, r, spec, density, t, true);
    }

    /// Paints the inner ridge (when `outer_cap` is off) or subtle ember bed + fine foreground motes.
    pub fn paint_cap(p: &mut Painter, r: RectF, spec: SnowSpec, now_ms: u64) {
        if r.w < 18.0 || r.h < 10.0 {
            return;
        }
        let spec = Self::resolved(spec);
        let t = now_ms as f32 / 1000.0;
        let density = spec.density.clamp(0.3, 2.2);
        if spec.effect == AmbientEffect::Embers {
            drift::paint_ember_bed(p, r, spec, t);
        } else if !spec.outer_cap {
            drift::paint_inner_drift(p, r, spec, t);
        }
        particles::paint_layer(p, r, spec, density, t, false);
    }

    /// Paints the unclipped sculpted snow/blossom/water ridge overflowing above the top rim plus sky flakes/splashes.
    pub fn paint_outer_cap(p: &mut Painter, canvas: RectF, spec: SnowSpec, now_ms: u64) {
        let spec = Self::resolved(spec);
        if canvas.w < 18.0 || spec.effect == AmbientEffect::Embers {
            return;
        }
        let t = now_ms as f32 / 1000.0;
        let peek = Self::outer_peek_dip(spec).min((canvas.h - 2.0).max(2.0));
        drift::paint_outer_ridge(p, canvas, peek, spec, t);
        particles::paint_outer_sparkles(p, canvas, peek, spec, t);
    }
}
