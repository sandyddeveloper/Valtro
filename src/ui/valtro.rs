//! Direct2D vector renderer for the official Valtro Option 2 emblem badge.

use std::f32::consts::PI;

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, ID2D1RenderTarget,
};

use crate::config::Rgba;
use crate::layout::RectF;
use crate::ui::painter::Painter;

/// Draws the Obsidian Squircle **Valtro** app mark inside `r`.
pub fn draw_badge(p: &mut Painter, r: RectF) {
    let rad = r.w.min(r.h) * 0.23;
    p.round_rect(r, rad, Rgba(0x0B, 0x0B, 0x16, 0xFF));
    p.push_clip(r);
    p.glow(r.x + r.w * 0.74, r.y + r.h * 0.26, r.w * 0.60, Rgba(0x68, 0x54, 0xFF, 0x38));

    let xf = |x: f32, y: f32| {
        let sx = (256.0 + (x - 256.0) * 0.87) / 512.0;
        let sy = (258.0 + (y - 256.0) * 0.87) / 512.0;
        Vector2 { x: r.x + sx * r.w, y: r.y + sy * r.h }
    };
    let mp = |sx: f32, sy: f32| (256.0 + (sx - 152.0) * 1.90, 258.0 + (sy - 82.0) * 1.90);

    // 1. Subtle back orbital arc behind the arms
    let orb_b = orbit_arc(256.0, 286.0, -18.5, 212.0, 58.0, 206.0, 53.0, -4.0, PI, 1.93 * PI, 16, &xf);
    fill_grad(p, &orb_b, xf(70.0, 300.0), xf(440.0, 195.0), &[(0.0, (0x46, 0x2A, 0xD7, 0x00)), (0.45, (0x54, 0x3A, 0xEC, 0x88)), (1.0, (0x54, 0x3A, 0xEC, 0x00))]);

    // 2. Left & stem silver-indigo V arm
    let left_arm = round_poly(
        &[mp(58.0, 37.0), mp(108.0, 37.0), mp(162.0, 116.0), mp(149.0, 142.0), mp(139.0, 142.0)],
        &[0.0, 28.0, 0.0, 24.0, 24.0],
        8,
        &xf,
    );
    fill_grad(p, &left_arm, xf(88.0, 142.0), xf(262.0, 375.0), &[(0.0, (0xFF, 0xFF, 0xFF, 0xFF)), (0.48, (0xEE, 0xF0, 0xFC, 0xFF)), (1.0, (0xC2, 0xC8, 0xEE, 0xFF))]);

    // 3. Detached electric-violet right wing
    let right_wing = round_poly(
        &[mp(179.0, 37.0), mp(228.0, 37.0), mp(191.0, 89.0), mp(148.0, 89.0)],
        &[32.0, 0.0, 0.0, 0.0],
        8,
        &xf,
    );
    fill_grad(p, &right_wing, xf(250.0, 256.0), xf(398.0, 142.0), &[(0.0, (0x34, 0x20, 0xD0, 0xFF)), (0.55, (0x54, 0x3E, 0xF6, 0xFF)), (1.0, (0x7C, 0x6E, 0xFF, 0xFF))]);

    // 4. Front orbit swoosh crossing the lower stem
    let orb_f = orbit_arc(256.0, 286.0, -18.5, 212.0, 58.0, 200.0, 48.0, -11.0, -0.14, 0.97 * PI, 24, &xf);
    fill_grad(
        p,
        &orb_f,
        xf(66.0, 336.0),
        xf(446.0, 212.0),
        &[(0.0, (0x4A, 0x2B, 0xE0, 0x20)), (0.20, (0x70, 0x59, 0xFF, 0xFF)), (0.50, (0xF8, 0xF8, 0xFF, 0xFF)), (0.76, (0x8C, 0x7C, 0xFF, 0xFF)), (1.0, (0x58, 0x42, 0xEC, 0xE6))],
    );

    // 5. Upper-right 4-point star
    let (sx, sy) = mp(251.0, 31.0);
    let star = star4(sx, sy, 24.0, 29.0, 0.22, &xf);
    p.fill_polygon(&star, Rgba(0x92, 0x86, 0xFF, 0xFF));

    p.pop_clip();
    p.round_rect_stroke(r, rad, 1.0, Rgba(0xFF, 0xFF, 0xFF, 0x22));
}

fn round_poly(verts: &[(f32, f32)], radii: &[f32], steps: usize, xf: &dyn Fn(f32, f32) -> Vector2) -> Vec<Vector2> {
    let mut out = Vec::new();
    let n = verts.len();
    for i in 0..n {
        let (px, py) = verts[(i + n - 1) % n];
        let (cx, cy) = verts[i];
        let (nx, ny) = verts[(i + 1) % n];
        let r = radii[i];
        if r <= 0.0 {
            out.push(xf(cx, cy));
            continue;
        }
        let (v1x, v1y, v2x, v2y) = (px - cx, py - cy, nx - cx, ny - cy);
        let (l1, l2) = (v1x.hypot(v1y), v2x.hypot(v2y));
        let d = r.min(l1 * 0.46).min(l2 * 0.46);
        let (ax, ay) = (cx + v1x / l1 * d, cy + v1y / l1 * d);
        let (bx, by) = (cx + v2x / l2 * d, cy + v2y / l2 * d);
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let u = 1.0 - t;
            out.push(xf(u * u * ax + 2.0 * u * t * cx + t * t * bx, u * u * ay + 2.0 * u * t * cy + t * t * by));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn orbit_arc(
    cx: f32, cy: f32, tilt_deg: f32, rx_o: f32, ry_o: f32, rx_i: f32, ry_i: f32, dy_i: f32,
    t0: f32, t1: f32, steps: usize, xf: &dyn Fn(f32, f32) -> Vector2,
) -> Vec<Vector2> {
    let th = tilt_deg.to_radians();
    let (ct, st) = (th.cos(), th.sin());
    let rot = |x: f32, y: f32| xf(cx + x * ct - y * st, cy + x * st + y * ct);
    let mut out = Vec::with_capacity((steps + 1) * 2);
    for i in 0..=steps {
        let a = t0 + (t1 - t0) * (i as f32 / steps as f32);
        out.push(rot(rx_o * a.cos(), ry_o * a.sin()));
    }
    for i in (0..=steps).rev() {
        let a = t0 + (t1 - t0) * (i as f32 / steps as f32);
        out.push(rot(rx_i * a.cos(), dy_i + ry_i * a.sin()));
    }
    out
}

fn star4(cx: f32, cy: f32, rx: f32, ry: f32, inner: f32, xf: &dyn Fn(f32, f32) -> Vector2) -> Vec<Vector2> {
    let m = inner * (rx + ry) * 0.5;
    let corners = [(cx, cy - ry, cx + m, cy - m, cx + rx, cy), (cx + rx, cy, cx + m, cy + m, cx, cy + ry), (cx, cy + ry, cx - m, cy + m, cx - rx, cy), (cx - rx, cy, cx - m, cy - m, cx, cy - ry)];
    let mut out = Vec::with_capacity(32);
    for (p0x, p0y, c1x, c1y, p2x, p2y) in corners {
        for s in 0..8 {
            let t = s as f32 / 8.0;
            let u = 1.0 - t;
            out.push(xf(u * u * p0x + 2.0 * u * t * c1x + t * t * p2x, u * u * p0y + 2.0 * u * t * c1y + t * t * p2y));
        }
    }
    out
}

fn fill_grad(p: &mut Painter, pts: &[Vector2], from: Vector2, to: Vector2, stops: &[(f32, (u8, u8, u8, u8))]) {
    if pts.len() < 3 {
        return;
    }
    let rt: &ID2D1RenderTarget = &p.ctx;
    let gstops: Vec<D2D1_GRADIENT_STOP> = stops
        .iter()
        .map(|&(position, (r, g, b, a))| D2D1_GRADIENT_STOP {
            position,
            color: D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: a as f32 / 255.0 },
        })
        .collect();
    unsafe {
        let Ok(factory) = p.ctx.GetFactory() else { return };
        let Ok(geo) = factory.CreatePathGeometry() else { return };
        let Ok(sink) = geo.Open() else { return };
        sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLines(&pts[1..]);
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        if sink.Close().is_err() {
            return;
        }
        let Ok(coll) = rt.CreateGradientStopCollection(&gstops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: from, endPoint: to };
        if let Ok(brush) = p.ctx.CreateLinearGradientBrush(&props, None, &coll) {
            p.ctx.FillGeometry(&geo, &brush, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::painter::shot;

    #[test]
    fn valtro_badge_renders_clean_emblem_pixels() {
        const S: u32 = 96;
        let dev = shot::device();
        let px = shot::drawn(&dev, (S, S), 1.0, (0, 0), Rgba(0, 0, 0, 0), |p| {
            draw_badge(p, RectF { x: 4.0, y: 4.0, w: 88.0, h: 88.0 });
        });
        let filled = px.chunks_exact(4).filter(|c| c[3] > 200).count();
        assert!(filled > 4000, "squircle badge fills interior pixels: {filled}");
    }
}
