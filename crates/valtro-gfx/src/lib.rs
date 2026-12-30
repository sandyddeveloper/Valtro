//! Cross-platform 2D vector, text, and hit-region renderer backed by `tiny-skia` and `fontdue`.

use std::sync::OnceLock;

use fontdue::{Font, FontSettings};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};
use valtro_core::color::Rgba;
use valtro_core::geometry::RectF;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug)]
pub struct TextStyle {
    pub size: f32,
    pub color: Rgba,
    pub align: Align,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self { size: 13.0, color: Rgba(0xF5, 0xF5, 0xF7, 0xFF), align: Align::Left }
    }
}

fn load_system_font() -> Option<Font> {
    let candidates: &[&str] = if cfg!(target_os = "macos") {
        &[
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
        ]
    } else if cfg!(target_os = "windows") {
        &[r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\arial.ttf"]
    } else {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
        ]
    };
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path)
            && let Ok(font) = Font::from_bytes(bytes, FontSettings::default())
        {
            return Some(font);
        }
    }
    None
}

pub fn system_font() -> Option<&'static Font> {
    static FONT: OnceLock<Option<Font>> = OnceLock::new();
    FONT.get_or_init(load_system_font).as_ref()
}

/// Software RGBA8888 canvas for cross-platform Valtro surfaces (macOS / Linux).
pub struct Canvas {
    pub pixmap: Pixmap,
    pub scale: f32,
}

impl Canvas {
    pub fn new(w_dip: f32, h_dip: f32, scale: f32) -> Option<Self> {
        let s = scale.max(1.0);
        let pw = (w_dip * s).ceil().max(1.0) as u32;
        let ph = (h_dip * s).ceil().max(1.0) as u32;
        Some(Self { pixmap: Pixmap::new(pw, ph)?, scale: s })
    }

    pub fn clear(&mut self) {
        self.pixmap.fill(Color::TRANSPARENT);
    }

    pub fn pixels(&self) -> &[u8] {
        self.pixmap.data()
    }

    pub fn size_px(&self) -> (u32, u32) {
        (self.pixmap.width(), self.pixmap.height())
    }

    pub fn round_rect(&mut self, r: RectF, radius: f32, c: Rgba) {
        let Some(path) = rounded_rect_path(r, radius) else { return };
        let mut paint = Paint::default();
        paint.set_color_rgba8(c.0, c.1, c.2, c.3);
        paint.anti_alias = true;
        self.pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::from_scale(self.scale, self.scale), None);
    }

    pub fn round_rect_stroke(&mut self, r: RectF, radius: f32, width: f32, c: Rgba) {
        let Some(path) = rounded_rect_path(r, radius) else { return };
        let mut paint = Paint::default();
        paint.set_color_rgba8(c.0, c.1, c.2, c.3);
        paint.anti_alias = true;
        let stroke = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        self.pixmap.stroke_path(&path, &paint, &stroke, Transform::from_scale(self.scale, self.scale), None);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, rad: f32, c: Rgba) {
        let mut pb = PathBuilder::new();
        pb.push_circle(cx, cy, rad);
        let Some(path) = pb.finish() else { return };
        let mut paint = Paint::default();
        paint.set_color_rgba8(c.0, c.1, c.2, c.3);
        paint.anti_alias = true;
        self.pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::from_scale(self.scale, self.scale), None);
    }

    pub fn stroke_points(&mut self, pts: &[(f32, f32)], width: f32, c: Rgba) {
        let Some((first, rest)) = pts.split_first() else { return };
        let mut pb = PathBuilder::new();
        pb.move_to(first.0, first.1);
        for &(x, y) in rest {
            pb.line_to(x, y);
        }
        let Some(path) = pb.finish() else { return };
        let mut paint = Paint::default();
        paint.set_color_rgba8(c.0, c.1, c.2, c.3);
        paint.anti_alias = true;
        let stroke = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        self.pixmap.stroke_path(&path, &paint, &stroke, Transform::from_scale(self.scale, self.scale), None);
    }

    pub fn text_width(&self, s: &str, size: f32) -> f32 {
        let Some(font) = system_font() else { return s.chars().count() as f32 * size * 0.55 };
        s.chars().map(|ch| font.metrics(ch, size).advance_width).sum()
    }

    pub fn text(&mut self, s: &str, r: RectF, st: &TextStyle) {
        let Some(font) = system_font() else { return };
        let px_size = st.size * self.scale;
        let mut total_w = 0.0f32;
        for ch in s.chars() {
            total_w += font.metrics(ch, px_size).advance_width;
        }
        let box_x = r.x * self.scale;
        let box_w = r.w * self.scale;
        let mut cursor_x = match st.align {
            Align::Left => box_x,
            Align::Center => box_x + (box_w - total_w) / 2.0,
            Align::Right => box_x + box_w - total_w,
        };
        let baseline_y = (r.y + r.h * 0.5) * self.scale + px_size * 0.35;
        let pw = self.pixmap.width() as i32;
        let ph = self.pixmap.height() as i32;
        let data = self.pixmap.data_mut();

        for ch in s.chars() {
            let (metrics, cov) = font.rasterize(ch, px_size);
            let gx = cursor_x.round() as i32 + metrics.xmin;
            let gy = baseline_y.round() as i32 - metrics.height as i32 - metrics.ymin;
            for row in 0..metrics.height {
                let dy = gy + row as i32;
                if dy < 0 || dy >= ph { continue; }
                for col in 0..metrics.width {
                    let dx = gx + col as i32;
                    if dx < 0 || dx >= pw { continue; }
                    let a = cov[row * metrics.width + col];
                    if a == 0 { continue; }
                    let alpha = (u16::from(a) * u16::from(st.color.3)) / 255;
                    let idx = ((dy * pw + dx) * 4) as usize;
                    blend_premul(&mut data[idx..idx + 4], st.color, alpha as u8);
                }
            }
            cursor_x += metrics.advance_width;
        }
    }
}

fn blend_premul(dst: &mut [u8], src: Rgba, alpha: u8) {
    let sa = u16::from(alpha);
    let inv = 255 - sa;
    dst[0] = ((u16::from(src.0) * sa + u16::from(dst[0]) * inv) / 255) as u8;
    dst[1] = ((u16::from(src.1) * sa + u16::from(dst[1]) * inv) / 255) as u8;
    dst[2] = ((u16::from(src.2) * sa + u16::from(dst[2]) * inv) / 255) as u8;
    dst[3] = (sa + (u16::from(dst[3]) * inv) / 255).min(255) as u8;
}

fn rounded_rect_path(r: RectF, radius: f32) -> Option<Path> {
    if r.w <= 0.0 || r.h <= 0.0 {
        return None;
    }
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    if rad <= 0.0 {
        let mut pb = PathBuilder::new();
        pb.push_rect(Rect::from_xywh(r.x, r.y, r.w, r.h)?);
        return pb.finish();
    }
    let k = rad * 0.552_284_8;
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let mut pb = PathBuilder::new();
    pb.move_to(x0 + rad, y0);
    pb.line_to(x1 - rad, y0);
    pb.cubic_to(x1 - rad + k, y0, x1, y0 + rad - k, x1, y0 + rad);
    pb.line_to(x1, y1 - rad);
    pb.cubic_to(x1, y1 - rad + k, x1 - rad + k, y1, x1 - rad, y1);
    pb.line_to(x0 + rad, y1);
    pb.cubic_to(x0 + rad - k, y1, x0, y1 - rad + k, x0, y1 - rad);
    pb.line_to(x0, y0 + rad);
    pb.cubic_to(x0, y0 + rad - k, x0 + rad - k, y0, x0 + rad, y0);
    pb.close();
    pb.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_draws_rounded_rect_and_text_with_nonzero_alpha() {
        let mut c = Canvas::new(160.0, 40.0, 1.0).unwrap();
        c.clear();
        c.round_rect(RectF { x: 2.0, y: 2.0, w: 156.0, h: 36.0 }, 18.0, Rgba(0x18, 0x18, 0x1B, 0xE0));
        c.text("Valtro", RectF { x: 0.0, y: 0.0, w: 160.0, h: 40.0 }, &TextStyle { align: Align::Center, ..Default::default() });
        assert!(c.pixels().chunks_exact(4).any(|px| px[3] > 100));
    }
}
