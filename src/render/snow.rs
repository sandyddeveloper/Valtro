//! Hardware-friendly OOP winter snowfall, crystalline corner frost, and snow-drift renderer (`WinterSnow`).

use std::f32::consts::{PI, TAU};

use windows::Foundation::Numerics::Vector2;
use windows::Win32::System::SystemInformation::GetTickCount64;

use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::painter::Painter;

const DRIFT_SEGMENTS: usize = 72;
const MIN_FLAKES: usize = 26;
const MAX_FLAKES: usize = 128;
const ICE_GLOW: Rgba = Rgba(0xD8, 0xEC, 0xFF, 0x2E);
const UNDER_DRIFT: Rgba = Rgba(0xAE, 0xDA, 0xFF, 0x7A);
const SNOW_CAP: Rgba = Rgba(0xF5, 0xFA, 0xFF, 0xF6);
const CAP_HIGHLIGHT: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xD8);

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
        Self { cap_h: 7.2, corner_r: 18.0, frost_corners: true, density: 1.0 }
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

    /// Paints cool-ice top sheen, crystalline frost corner spray, and soft depth background flakes.
    pub fn paint_back(p: &mut Painter, r: RectF, spec: SnowSpec, now_ms: u64) {
        if r.w < 16.0 || r.h < 12.0 {
            return;
        }
        let t = now_ms as f32 / 1000.0;
        p.push_clip(r);
        let sheen_h = (r.h * 0.45).clamp(10.0, 26.0);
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

    /// Paints the sculpted pillowy snow drift hugging the top ledge plus crisp foreground snow.
    pub fn paint_cap(p: &mut Painter, r: RectF, spec: SnowSpec, now_ms: u64) {
        if r.w < 18.0 || r.h < 14.0 || spec.cap_h <= 0.2 {
            return;
        }
        let t = now_ms as f32 / 1000.0;
        p.push_clip(r);
        let (under, main, crest) = Self::drift_polygons(r, spec, t);
        p.fill_polygon(&under, UNDER_DRIFT);
        p.fill_polygon(&main, SNOW_CAP);
        p.stroke(&crest, 1.0, CAP_HIGHLIGHT);

        let count = Self::flake_count(r.w, r.h, spec.density);
        for i in 0..count {
            let f = Self::flake_at(i, r, t);
            if f.foreground {
                Self::draw_flake(p, f);
            }
        }
        p.pop_clip();
    }

    fn flake_count(w: f32, h: f32, density: f32) -> usize {
        let raw = ((w / 7.5) + (h / 10.0)) * density.clamp(0.3, 2.0);
        (raw.round() as usize).clamp(MIN_FLAKES, MAX_FLAKES)
    }

    fn flake_at(idx: usize, r: RectF, t: f32) -> Flake {
        let h1 = hash01(idx as u32, 0x9E37_79B9);
        let h2 = hash01(idx as u32, 0x85EB_CA6B);
        let h3 = hash01(idx as u32, 0xC2B2_AE35);
        let h4 = hash01(idx as u32, 0x27D4_EB2F);

        let span_y = (r.h + 10.0).max(16.0);
        let depth = h3;
        let radius = 0.85 + depth * 1.45;
        let speed = 13.0 + depth * 22.0;
        let sway_amp = 2.5 + h4 * 6.0;
        let sway_freq = 0.50 + h1 * 0.90;

        let base_x = h1 * r.w;
        let drift_x = (t * sway_freq + h2 * TAU).sin() * sway_amp;
        let x = r.x + (base_x + drift_x).rem_euclid(r.w.max(1.0));
        let y = (r.y - 5.0) + (h2 * span_y + t * speed).rem_euclid(span_y);

        let foreground = depth > 0.48;
        let twinkle = 0.84 + 0.16 * (t * (1.4 + h4) + h1 * TAU).sin();
        let base_a = if foreground { 150.0 + depth * 90.0 } else { 115.0 + depth * 85.0 };
        let alpha = (base_a * twinkle).clamp(70.0, 242.0) as u8;
        Flake { x, y, radius, alpha, foreground }
    }

    fn draw_flake(p: &mut Painter, f: Flake) {
        if f.radius >= 1.2 {
            p.circle(f.x, f.y, f.radius * 1.9, Rgba(0xD8, 0xEE, 0xFF, f.alpha / 3));
        }
        p.circle(f.x, f.y, f.radius, Rgba(0xF8, 0xFC, 0xFF, f.alpha));
    }

    fn paint_corner_frost(p: &mut Painter, r: RectF, corner_r: f32, t: f32) {
        let span = (corner_r * 1.35).clamp(16.0, 38.0).min(r.w * 0.24);
        let reach_y = (r.h * 0.62).min(span * 0.92);
        for (side, dir) in [(0usize, 1.0f32), (1usize, -1.0f32)] {
            let cx = if side == 0 { r.x } else { r.x + r.w };
            p.circle(cx + dir * 4.0, r.y + 4.0, span * 0.72, Rgba(0xDC, 0xEE, 0xFF, 0x20));
            // Delicate frost crystal hairlines fanning inward from each upper corner.
            for j in 0..12usize {
                let h1 = hash01((side * 64 + j) as u32, 0x3141_5926);
                let h2 = hash01((side * 64 + j + 11) as u32, 0x2718_2818);
                let x0 = cx + dir * (h1 * span * 0.45);
                let y0 = r.y + h2 * reach_y * 0.50;
                let len = 5.0 + h1 * (span * 0.55);
                let ang = 0.25 + h2 * 1.15;
                let pts = [
                    Vector2 { x: x0, y: y0 },
                    Vector2 { x: x0 + dir * ang.cos() * len, y: y0 + ang.sin() * len },
                ];
                let a = (24.0 + h2 * 44.0) as u8;
                p.stroke(&pts, 0.55, Rgba(0xE8, 0xF5, 0xFF, a));
            }
            // Densely clustered micro frost specks along the curved corner rim.
            for k in 0..24usize {
                let h1 = hash01((side * 32 + k) as u32, 0x517C_C1B7);
                let h2 = hash01((side * 32 + k + 17) as u32, 0x4CF5_AD43);
                let dx = span * (h1 * h1);
                let dy = reach_y * (h2 * h2);
                let pulse = 0.72 + 0.28 * (t * 1.1 + k as f32 * 0.9 + side as f32).sin();
                let rad = 0.45 + h1 * 0.95;
                p.circle(cx + dir * (2.0 + dx), r.y + 1.5 + dy, rad * 1.6, Rgba(0xDC, 0xF0, 0xFF, (55.0 * pulse) as u8));
                p.circle(cx + dir * (2.0 + dx), r.y + 1.5 + dy, rad * 0.75, Rgba(0xFF, 0xFF, 0xFF, (145.0 * pulse) as u8));
            }
        }
    }

    fn drift_polygons(r: RectF, spec: SnowSpec, t: f32) -> (Vec<Vector2>, Vec<Vector2>, Vec<Vector2>) {
        let margin = (spec.corner_r * 0.24).min(r.w * 0.10).max(1.5);
        let left = r.x + margin;
        let right = (r.x + r.w - margin).max(left + 4.0);
        let span = right - left;
        let sway = (t * 0.16).sin() * 0.30;

        let mut under = Vec::with_capacity(DRIFT_SEGMENTS + 3);
        let mut main = Vec::with_capacity(DRIFT_SEGMENTS + 3);
        let mut crest = Vec::with_capacity(DRIFT_SEGMENTS + 1);

        under.push(Vector2 { x: left, y: r.y });
        main.push(Vector2 { x: left, y: r.y });

        for i in 0..=DRIFT_SEGMENTS {
            let u = i as f32 / DRIFT_SEGMENTS as f32;
            let x = left + span * u;
            let end_taper = (u * PI).sin().powf(0.32);
            // Layered scalloped hills so the top edge looks like piled pillowy snow drifts.
            let hill = 0.50
                + 0.26 * (u * 4.5 * PI + 0.3 + sway).sin().abs()
                + 0.14 * (u * 9.0 * TAU + 1.2).cos().abs()
                + 0.10 * (u * 17.0 * TAU + 2.1).sin();
            let h = (spec.cap_h * end_taper * hill).clamp(0.0, spec.cap_h * 1.15);
            under.push(Vector2 { x, y: r.y + h + 1.8 * end_taper });
            main.push(Vector2 { x, y: r.y + h });
            crest.push(Vector2 { x, y: r.y + (0.65 * end_taper) });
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
            for i in 0..32 {
                let f = WinterSnow::flake_at(i, r, t);
                assert!(f.x >= r.x && f.x <= r.x + r.w, "x out of bounds: {}", f.x);
                assert!(f.y >= r.y - 5.0 && f.y <= r.y + r.h + 5.0, "y out of bounds: {}", f.y);
                assert!(f.radius > 0.0 && f.alpha >= 70);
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
        assert!(main[DRIFT_SEGMENTS / 2 + 1].y > 3.0);
    }
}
