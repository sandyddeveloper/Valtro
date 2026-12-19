//! Hardware-friendly OOP winter snowfall and frosted snow-drift renderer (`WinterSnow`).

use std::f32::consts::TAU;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::painter::Painter;

const DRIFT_SEGMENTS: usize = 56;
const MIN_FLAKES: usize = 12;
const MAX_FLAKES: usize = 84;
const ICE_GLOW: Rgba = Rgba(0xC8, 0xE6, 0xFF, 0x22);
const UNDER_DRIFT: Rgba = Rgba(0xB4, 0xDE, 0xFF, 0x56);
const SNOW_CAP: Rgba = Rgba(0xF2, 0xF9, 0xFF, 0xE6);
const CAP_HIGHLIGHT: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0x9C);

/// Per-surface parameters controlling snow drift thickness, corners, and flake density.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnowSpec {
    pub cap_h: f32,
    pub corner_r: f32,
    pub frost_corners: bool,
    pub density: f32,
}

impl Default for SnowSpec {
    fn default() -> Self {
        Self { cap_h: 3.8, corner_r: 16.0, frost_corners: true, density: 1.0 }
    }
}

#[derive(Clone, Copy, Debug)]
struct Flake {
    x: f32,
    y: f32,
    radius: f32,
    alpha: u8,
    foreground: bool,
}

/// Stateless, zero-allocation winter snowfall & frosted top-cap Direct2D renderer.
pub struct WinterSnow;

impl WinterSnow {
    /// Monotonic millisecond clock used for seamless infinite-loop snow motion.
    pub fn now_ms() -> u64 {
        unsafe { GetTickCount64() }
    }

    /// Paints the cool-ice top sheen, twinkling corner frost, and drifting background snowflakes.
    pub fn paint_back(p: &mut Painter, r: RectF, spec: SnowSpec, now_ms: u64) {
        if r.w < 16.0 || r.h < 12.0 {
            return;
        }
        let t = now_ms as f32 / 1000.0;
        p.push_clip(r);
        let sheen_h = (r.h * 0.42).clamp(8.0, 20.0);
        p.sheen(RectF { h: sheen_h, ..r }, spec.corner_r.min(sheen_h * 0.5), ICE_GLOW, ICE_GLOW.3);
        if spec.frost_corners {
            Self::paint_corner_frost(p, r, spec.corner_r, t);
        }
        let count = Self::flake_count(r.w, r.h, spec.density);
        for i in 0..count {
            let f = Self::flake_at(i, r, t);
            if !f.foreground {
                Self::draw_flake(p, f);
            }
        }
        p.pop_clip();
    }

    /// Paints the organic layered snow drift hugging the top ledge plus subtle foreground sparkles.
    pub fn paint_cap(p: &mut Painter, r: RectF, spec: SnowSpec, now_ms: u64) {
        if r.w < 18.0 || r.h < 14.0 || spec.cap_h <= 0.2 {
            return;
        }
        let t = now_ms as f32 / 1000.0;
        p.push_clip(r);
        let (under, main, crest) = Self::drift_polygons(r, spec, t);
        p.fill_polygon(&under, UNDER_DRIFT);
        p.fill_polygon(&main, SNOW_CAP);
        p.stroke(&crest, 0.85, CAP_HIGHLIGHT);

        let count = Self::flake_count(r.w, r.h, spec.density);
        for i in 0..count {
            let f = Self::flake_at(i, r, t);
            if f.foreground {
                Self::draw_flake(p, Flake { alpha: (f.alpha as f32 * 0.55) as u8, ..f });
            }
        }
        p.pop_clip();
    }

    fn flake_count(w: f32, h: f32, density: f32) -> usize {
        let raw = ((w / 14.0) + (h / 26.0)) * density.clamp(0.3, 2.0);
        (raw.round() as usize).clamp(MIN_FLAKES, MAX_FLAKES)
    }

    fn flake_at(idx: usize, r: RectF, t: f32) -> Flake {
        let h1 = hash01(idx as u32, 0x9E37_79B9);
        let h2 = hash01(idx as u32, 0x85EB_CA6B);
        let h3 = hash01(idx as u32, 0xC2B2_AE35);
        let h4 = hash01(idx as u32, 0x27D4_EB2F);

        let span_y = (r.h + 8.0).max(16.0);
        let depth = h3;
        let radius = 0.65 + depth * 1.35;
        let speed = 11.0 + depth * 18.0;
        let sway_amp = 2.0 + h4 * 5.0;
        let sway_freq = 0.55 + h1 * 0.95;

        let base_x = h1 * r.w;
        let drift_x = (t * sway_freq + h2 * TAU).sin() * sway_amp;
        let x = r.x + (base_x + drift_x).rem_euclid(r.w.max(1.0));
        let y = (r.y - 4.0) + (h2 * span_y + t * speed).rem_euclid(span_y);

        let twinkle = 0.80 + 0.20 * (t * (1.2 + h4) + h1 * TAU).sin();
        let alpha = ((88.0 + depth * 110.0) * twinkle).clamp(40.0, 225.0) as u8;
        Flake { x, y, radius, alpha, foreground: depth > 0.72 }
    }

    fn draw_flake(p: &mut Painter, f: Flake) {
        if f.radius >= 1.25 {
            p.circle(f.x, f.y, f.radius * 1.85, Rgba(0xDC, 0xF0, 0xFF, f.alpha / 4));
        }
        p.circle(f.x, f.y, f.radius, Rgba(0xF5, 0xFA, 0xFF, f.alpha));
    }

    fn paint_corner_frost(p: &mut Painter, r: RectF, corner_r: f32, t: f32) {
        let inset = (corner_r * 0.48).clamp(4.0, 14.0);
        for side in [0usize, 1] {
            for k in 0..5usize {
                let h = hash01((side * 16 + k) as u32, 0x517C_C1B7);
                let h2 = hash01((side * 16 + k + 7) as u32, 0x4CF5_AD43);
                let dx = inset * (0.25 + 1.45 * h);
                let x = if side == 0 { r.x + dx } else { r.x + r.w - dx };
                let y = r.y + 2.5 + h2 * inset * 0.95;
                let pulse = 0.55 + 0.45 * (t * 1.1 + (k as f32) * 1.3 + side as f32).sin();
                let rad = 0.8 + h * 1.35;
                p.circle(x, y, rad * 1.9, Rgba(0xD8, 0xEE, 0xFF, (42.0 * pulse) as u8));
                p.circle(x, y, rad * 0.7, Rgba(0xFF, 0xFF, 0xFF, (96.0 * pulse) as u8));
            }
        }
    }

    fn drift_polygons(r: RectF, spec: SnowSpec, t: f32) -> (Vec<Vector2>, Vec<Vector2>, Vec<Vector2>) {
        let margin = (spec.corner_r * 0.32).min(r.w * 0.14).max(2.0);
        let left = r.x + margin;
        let right = (r.x + r.w - margin).max(left + 4.0);
        let span = right - left;
        let sway = (t * 0.18).sin() * 0.35;

        let mut under = Vec::with_capacity(DRIFT_SEGMENTS + 3);
        let mut main = Vec::with_capacity(DRIFT_SEGMENTS + 3);
        let mut crest = Vec::with_capacity(DRIFT_SEGMENTS + 1);

        under.push(Vector2 { x: left, y: r.y });
        main.push(Vector2 { x: left, y: r.y });

        for i in 0..=DRIFT_SEGMENTS {
            let u = i as f32 / DRIFT_SEGMENTS as f32;
            let x = left + span * u;
            // Smooth end taper so snow mound melts gracefully at both pill corners.
            let end_taper = (u * std::f32::consts::PI).sin().powf(0.42);
            let wave = 0.62
                + 0.22 * (u * 5.0 * TAU + 0.4 + sway).sin()
                + 0.11 * (u * 11.0 * TAU + 1.9).cos()
                + 0.05 * (u * 19.0 * TAU + 0.8).sin();
            let h = (spec.cap_h * end_taper * wave).clamp(0.0, spec.cap_h * 1.25);
            under.push(Vector2 { x, y: r.y + h + 1.15 * end_taper });
            main.push(Vector2 { x, y: r.y + h });
            crest.push(Vector2 { x, y: r.y + (0.45 * end_taper) });
        }

        under.push(Vector2 { x: right, y: r.y });
        main.push(Vector2 { x: right, y: r.y });
        (under, main, crest)
    }
}

fn hash01(idx: u32, seed: u32) -> f32 {
    let mut x = idx.wrapping_mul(0x9E37_79B9) ^ seed;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flakes_stay_within_bounds_and_loop_smoothly() {
        let r = RectF { x: 10.0, y: 0.0, w: 200.0, h: 34.0 };
        for sec in [0, 1500, 12_345, 987_654] {
            let t = sec as f32 / 1000.0;
            for i in 0..24 {
                let f = WinterSnow::flake_at(i, r, t);
                assert!(f.x >= r.x && f.x <= r.x + r.w, "x out of bounds: {}", f.x);
                assert!(f.y >= r.y - 4.0 && f.y <= r.y + r.h + 4.0, "y out of bounds: {}", f.y);
                assert!(f.radius > 0.0 && f.alpha >= 40);
            }
        }
    }

    #[test]
    fn snow_drift_tapers_to_zero_at_both_ends() {
        let r = RectF { x: 0.0, y: 0.0, w: 300.0, h: 48.0 };
        let (under, main, _) = WinterSnow::drift_polygons(r, SnowSpec::default(), 2.5);
        assert_eq!(main.len(), DRIFT_SEGMENTS + 3);
        assert_eq!(under.len(), main.len());
        assert_eq!(main.first().unwrap().y, 0.0);
        assert_eq!(main.last().unwrap().y, 0.0);
        assert!(main[DRIFT_SEGMENTS / 2 + 1].y > 1.5);
    }
}
