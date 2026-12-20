//! Direct2D bitmap, vector geometry, chart, gradient, glow, and SVG drawing primitives.

use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_CAP_STYLE_ROUND, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LINE_JOIN_ROUND,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, ID2D1Bitmap1, ID2D1DeviceContext5,
    ID2D1LinearGradientBrush, ID2D1PathGeometry, ID2D1RenderTarget, ID2D1SvgDocument,
};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{Interface, Result};

use super::{Painter, d2d_color, d2d_rect};
use crate::config::Rgba;
use crate::layout::RectF;

const SVG_SIDE: f32 = 24.0;

impl Painter<'_> {
    pub fn crisp_image(&mut self, bmp: &ID2D1Bitmap1, r: RectF) {
        unsafe {
            let mut t = Matrix3x2::default();
            self.ctx.GetTransform(&mut t);
            let px = bmp.GetPixelSize();
            let r = r.centred_pixels(px.width, px.height, t.m11);
            let _ = self.ctx.DrawBitmap(bmp, Some(&d2d_rect(r)), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None);
        }
    }

    pub fn scaled_image(&mut self, bmp: &ID2D1Bitmap1, r: RectF) {
        unsafe {
            let _ = self.ctx.DrawBitmap(bmp, Some(&d2d_rect(r)), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None);
        }
    }

    pub fn image(&mut self, bmp: &ID2D1Bitmap1, r: RectF, radius: f32) {
        unsafe {
            let size = bmp.GetSize();
            if size.width <= 0.0 || size.height <= 0.0 {
                return;
            }
            let Ok(brush) = self.ctx.CreateBitmapBrush(bmp, None, None) else { return };
            let s = (r.w / size.width).max(r.h / size.height);
            let (dx, dy) = ((r.w - size.width * s) / 2.0, (r.h - size.height * s) / 2.0);
            brush.SetTransform(&(Matrix3x2 { m11: s, m12: 0.0, m21: 0.0, m22: s, m31: r.x + dx, m32: r.y + dy }));
            let rr = D2D1_ROUNDED_RECT { rect: d2d_rect(r), radiusX: radius, radiusY: radius };
            self.ctx.FillRoundedRectangle(&rr, &brush);
        }
    }

    fn geometry(&self, pts: &[Vector2], fill: bool) -> Option<ID2D1PathGeometry> {
        if pts.len() < 2 {
            return None;
        }
        unsafe {
            let geo = self.ctx.GetFactory().ok()?.CreatePathGeometry().ok()?;
            let sink = geo.Open().ok()?;
            sink.BeginFigure(pts[0], if fill { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
            sink.AddLines(&pts[1..]);
            sink.EndFigure(if fill { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            sink.Close().ok()?;
            Some(geo)
        }
    }

    fn path(&mut self, pts: &[Vector2], fill: bool, width: f32, c: Rgba) {
        let Some(geo) = self.geometry(pts, fill) else { return };
        self.set(c);
        unsafe {
            let Ok(factory) = self.ctx.GetFactory() else { return };
            if fill {
                self.ctx.FillGeometry(&geo, &self.brush, None);
                return;
            }
            let props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                ..Default::default()
            };
            let style = factory.CreateStrokeStyle(&props, None).ok();
            self.ctx.DrawGeometry(&geo, &self.brush, width, style.as_ref());
        }
    }

    pub fn fill_polygon(&mut self, pts: &[Vector2], c: Rgba) { self.path(pts, true, 0.0, c); }
    pub fn stroke(&mut self, pts: &[Vector2], width: f32, c: Rgba) { self.path(pts, false, width, c); }

    /// Fills `pts` with a multi-stop linear gradient between `from` and `to`.
    pub fn fill_gradient_polygon(&mut self, pts: &[Vector2], from: Vector2, to: Vector2, stops: &[(f32, Rgba)]) {
        if pts.len() < 3 || stops.is_empty() {
            return;
        }
        let Some(geo) = self.geometry(pts, true) else { return };
        let gstops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|&(position, c)| D2D1_GRADIENT_STOP { position, color: d2d_color(c) })
            .collect();
        let rt: &ID2D1RenderTarget = &self.ctx;
        unsafe {
            let Ok(coll) = rt.CreateGradientStopCollection(&gstops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: from, endPoint: to };
            if let Ok(brush) = self.ctx.CreateLinearGradientBrush(&props, None, &coll) {
                self.ctx.FillGeometry(&geo, &brush, None);
            }
        }
    }

    /// Fills a rounded rectangle with a multi-stop linear gradient clipped cleanly inside `r`.
    pub fn fill_gradient_round_rect(&mut self, r: RectF, radius: f32, from: Vector2, to: Vector2, stops: &[(f32, Rgba)]) {
        if r.w <= 0.0 || r.h <= 0.0 || stops.is_empty() {
            return;
        }
        let gstops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|&(position, c)| D2D1_GRADIENT_STOP { position, color: d2d_color(c) })
            .collect();
        let rt: &ID2D1RenderTarget = &self.ctx;
        unsafe {
            let Ok(coll) = rt.CreateGradientStopCollection(&gstops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: from, endPoint: to };
            if let Ok(brush) = self.ctx.CreateLinearGradientBrush(&props, None, &coll) {
                let rr = D2D1_ROUNDED_RECT { rect: d2d_rect(r), radiusX: radius, radiusY: radius };
                self.ctx.FillRoundedRectangle(&rr, &brush);
            }
        }
    }

    /// Fills an ellipse centered at `(cx, cy)` with radii `(rx, ry)` rotated by `angle_rad`.
    pub fn fill_rotated_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, angle_rad: f32, c: Rgba) {
        self.set(c);
        let (sin, cos) = angle_rad.sin_cos();
        unsafe {
            let mut prev = Matrix3x2::default();
            self.ctx.GetTransform(&mut prev);
            let rot = Matrix3x2 {
                m11: cos,
                m12: sin,
                m21: -sin,
                m22: cos,
                m31: cx - cx * cos + cy * sin,
                m32: cy - cx * sin - cy * cos,
            };
            self.ctx.SetTransform(&(rot * prev));
            let e = D2D1_ELLIPSE { point: Vector2 { x: cx, y: cy }, radiusX: rx, radiusY: ry };
            self.ctx.FillEllipse(&e, &self.brush);
            self.ctx.SetTransform(&prev);
        }
    }

    pub fn area_chart(&mut self, values: &[f32], capacity: usize, r: RectF, c: Rgba) {
        const PER_SEG: usize = 4;
        if values.len() < 2 || capacity < 2 {
            return;
        }
        let curve = crate::ui::curves::smooth(values, PER_SEG);
        let step = r.w / ((capacity - 1) * PER_SEG) as f32;
        let right = r.x + r.w;
        let last = curve.len() - 1;
        let pts: Vec<Vector2> = curve
            .iter()
            .enumerate()
            .map(|(i, v)| Vector2 { x: right - (last - i) as f32 * step, y: r.y + r.h - v * r.h })
            .collect();
        let bottom = r.y + r.h;
        let mut area = pts.clone();
        area.push(Vector2 { x: right, y: bottom });
        area.push(Vector2 { x: pts[0].x, y: bottom });
        if let Some(fill) = self.fade_brush(r, c)
            && let Some(geo) = self.geometry(&area, true)
        {
            unsafe { self.ctx.FillGeometry(&geo, &fill, None) }
        }
        self.stroke(&pts, 1.6, c);
        let end = pts[last];
        self.circle(end.x, end.y, 2.4, c);
    }

    pub fn fading_stroke(&mut self, pts: &[Vector2], width: f32, c: Rgba, from: Vector2, to: Vector2) {
        if let (Some(geo), Some(brush)) = (self.geometry(pts, false), self.gradient(c, c.3, from, to)) {
            unsafe { self.ctx.DrawGeometry(&geo, &brush, width, None) }
        }
    }

    fn fade_brush(&self, r: RectF, c: Rgba) -> Option<ID2D1LinearGradientBrush> {
        self.gradient(c, 0x55, Vector2 { x: r.x, y: r.y }, Vector2 { x: r.x, y: r.y + r.h })
    }

    pub(crate) fn gradient(&self, c: Rgba, alpha: u8, from: Vector2, to: Vector2) -> Option<ID2D1LinearGradientBrush> {
        let stop = |position: f32, a: u8| D2D1_GRADIENT_STOP { position, color: d2d_color(Rgba(c.0, c.1, c.2, a)) };
        let rt: &ID2D1RenderTarget = &self.ctx;
        unsafe {
            let stops = rt.CreateGradientStopCollection(&[stop(0.0, alpha), stop(1.0, 0x00)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: from, endPoint: to };
            self.ctx.CreateLinearGradientBrush(&props, None, &stops).ok()
        }
    }

    pub fn glow(&mut self, cx: f32, cy: f32, radius: f32, c: Rgba) {
        let stop = |position: f32, a: u8| D2D1_GRADIENT_STOP { position, color: d2d_color(Rgba(c.0, c.1, c.2, a)) };
        let rt: &ID2D1RenderTarget = &self.ctx;
        unsafe {
            let Ok(stops) = rt.CreateGradientStopCollection(&[stop(0.0, c.3), stop(0.55, c.3 / 3), stop(1.0, 0)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2 { x: cx, y: cy }, gradientOriginOffset: Vector2::default(), radiusX: radius, radiusY: radius };
            if let Ok(b) = self.ctx.CreateRadialGradientBrush(&props, None, &stops) {
                self.ctx.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { x: cx, y: cy }, radiusX: radius, radiusY: radius }, &b);
            }
        }
    }

    pub fn load_svg(&self, xml: &str) -> Result<ID2D1SvgDocument> {
        unsafe {
            let data = SHCreateMemStream(Some(xml.as_bytes())).ok_or(windows::Win32::Foundation::E_OUTOFMEMORY)?;
            self.ctx.cast::<ID2D1DeviceContext5>()?.CreateSvgDocument(&data, D2D_SIZE_F { width: SVG_SIDE, height: SVG_SIDE })
        }
    }

    pub fn svg(&mut self, doc: &ID2D1SvgDocument, r: RectF) {
        let Ok(ctx) = self.ctx.cast::<ID2D1DeviceContext5>() else { return };
        unsafe {
            let mut was = Matrix3x2::default();
            ctx.GetTransform(&mut was);
            let k = r.w.min(r.h) / SVG_SIDE;
            ctx.SetTransform(&(Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: r.x, m32: r.y } * was));
            ctx.DrawSvgDocument(doc);
            ctx.SetTransform(&was);
        }
    }
}
