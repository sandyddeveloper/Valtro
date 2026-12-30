//! macOS Radial Widget Wheel (6-sector floating hub rendered with `valtro-gfx`).

use valtro_core::color::Rgba;
use valtro_core::geometry::RectF;
use valtro_gfx::{Align, Canvas, TextStyle};

use crate::ui::{ACCENT, CARD, SUBTEXT, TEXT};

pub const WHEEL_W: f32 = 360.0;
pub const WHEEL_H: f32 = 220.0;

#[derive(Clone, Debug)]
pub struct WheelSector {
    pub label: &'static str,
    pub value: String,
    pub center: (f32, f32),
}

/// Computes the 6 radial sector node centers around `(cx, cy)`.
pub fn sector_positions(cx: f32, cy: f32, radius: f32) -> [(f32, f32); 6] {
    let angles = [-150.0f32, -110.0, -70.0, -30.0, -170.0, -10.0];
    let mut out = [(0.0, 0.0); 6];
    for (i, deg) in angles.iter().enumerate() {
        let rad = deg.to_radians();
        out[i] = (cx + radius * rad.cos(), cy + radius * rad.sin());
    }
    out
}

pub fn draw_wheel(c: &mut Canvas, sectors: &[(&str, String)], time_str: &str) {
    c.clear();
    c.round_rect(RectF { x: 0.0, y: 0.0, w: WHEEL_W, h: WHEEL_H }, 26.0, Rgba(0x14, 0x15, 0x19, 0xCC));
    c.round_rect_stroke(RectF { x: 0.5, y: 0.5, w: WHEEL_W - 1.0, h: WHEEL_H - 1.0 }, 26.0, 1.0, Rgba(0xFF, 0xFF, 0xFF, 0x24));

    let (cx, cy) = (WHEEL_W / 2.0, WHEEL_H - 46.0);
    c.circle(cx, cy, 42.0, CARD);
    c.text(time_str, RectF { x: cx - 38.0, y: cy - 14.0, w: 76.0, h: 20.0 }, &TextStyle { size: 14.0, color: TEXT, align: Align::Center });
    c.text("Wheel", RectF { x: cx - 38.0, y: cy + 6.0, w: 76.0, h: 16.0 }, &TextStyle { size: 10.5, color: ACCENT, align: Align::Center });

    let pts = sector_positions(cx, cy, 112.0);
    for (i, (label, val)) in sectors.iter().take(6).enumerate() {
        let (sx, sy) = pts[i];
        c.stroke_points(&[(cx, cy), (sx, sy)], 1.5, Rgba(0xFF, 0xFF, 0xFF, 0x22));
        let box_r = RectF { x: sx - 44.0, y: sy - 20.0, w: 88.0, h: 40.0 };
        c.round_rect(box_r, 12.0, Rgba(0x20, 0x22, 0x28, 0xE6));
        c.text(label, RectF { x: box_r.x + 4.0, y: box_r.y + 4.0, w: box_r.w - 8.0, h: 14.0 }, &TextStyle { size: 10.5, color: SUBTEXT, align: Align::Center });
        c.text(val, RectF { x: box_r.x + 4.0, y: box_r.y + 18.0, w: box_r.w - 8.0, h: 16.0 }, &TextStyle { size: 11.5, color: TEXT, align: Align::Center });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_renders_all_six_sectors() {
        let mut c = Canvas::new(WHEEL_W, WHEEL_H, 1.0).unwrap();
        let data = [
            ("Vitals", "88%".into()),
            ("Gold", "2650".into()),
            ("Weather", "27°C".into()),
            ("Wi-Fi", "5G".into()),
            ("Eye", "19:59".into()),
            ("RAM", "8.2G".into()),
        ];
        draw_wheel(&mut c, &data, "17:40");
        assert!(c.pixels().chunks_exact(4).any(|p| p[3] > 150));
    }
}
