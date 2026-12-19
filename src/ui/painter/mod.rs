//! Direct2D + DirectWrite drawing facade operating in DIPs over Composition surfaces.

pub mod media;
#[cfg(test)]
pub mod shot;
pub mod text;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::HashMap;

use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::UI::Composition::CompositionDrawingSurface;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ELLIPSE, D2D1_ROUNDED_RECT, ID2D1DeviceContext,
    ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{IDWriteFactory, IDWriteTextFormat};
use windows::Win32::System::WinRT::Composition::ICompositionDrawingSurfaceInterop;
use windows::core::{Interface, Result};

use crate::config::{Rgba, Theme};
use crate::i18n::Lang;
use crate::layout::RectF;
use crate::ui::hover::Shape;

/// Horizontal text alignment within a bounding rectangle.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// Text styling options for DirectWrite rendering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: u16,
    pub color: Rgba,
    pub align: Align,
    pub ellipsis: bool,
    pub mono: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: 13.0,
            weight: 400,
            color: Rgba(0xFF, 0xFF, 0xFF, 0xFF),
            align: Align::Left,
            ellipsis: true,
            mono: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Family {
    Text,
    Icon,
    Mono,
}

/// Caches `IDWriteTextFormat` instances keyed by font properties and locale.
#[derive(Default)]
pub struct TextCache {
    pub(crate) formats: RefCell<HashMap<(u32, u16, Family, Align, bool, Lang, bool), IDWriteTextFormat>>,
}

pub(crate) fn d2d_color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.0 as f32 / 255.0,
        g: c.1 as f32 / 255.0,
        b: c.2 as f32 / 255.0,
        a: c.3 as f32 / 255.0,
    }
}

pub(crate) fn d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }
}

pub(crate) fn place(ctx: &ID2D1DeviceContext, scale: f32, offset: POINT) {
    unsafe {
        ctx.SetDpi(96.0, 96.0);
        ctx.SetTransform(&Matrix3x2 {
            m11: scale,
            m12: 0.0,
            m21: 0.0,
            m22: scale,
            m31: offset.x as f32,
            m32: offset.y as f32,
        });
    }
}

/// Begins a Direct2D drawing session on `surface`, executes `f`, and commits the surface.
pub fn draw_on<F: FnOnce(&mut Painter)>(
    surface: &CompositionDrawingSurface,
    dwrite: &IDWriteFactory,
    cache: &TextCache,
    theme: &Theme,
    scale: f32,
    f: F,
) -> Result<()> {
    unsafe {
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let mut offset = POINT::default();
        let ctx: ID2D1DeviceContext = interop.BeginDraw(None, &mut offset)?;
        place(&ctx, scale, offset);
        ctx.Clear(Some(&D2D1_COLOR_F::default()));
        let brush = ctx.CreateSolidColorBrush(&d2d_color(theme.text), None)?;
        let mut painter = Painter { ctx, theme, dwrite, cache, brush, shapes: None };
        f(&mut painter);
        interop.EndDraw()
    }
}

/// Encapsulates Direct2D/DirectWrite drawing operations on an active surface.
pub struct Painter<'a> {
    pub ctx: ID2D1DeviceContext,
    pub theme: &'a Theme,
    pub(crate) dwrite: &'a IDWriteFactory,
    pub(crate) cache: &'a TextCache,
    pub(crate) brush: ID2D1SolidColorBrush,
    shapes: Option<Vec<Shape>>,
}

impl Painter<'_> {
    pub fn keep_shapes(&mut self) {
        self.shapes = Some(Vec::new());
    }

    pub fn take_shapes(&mut self) -> Vec<Shape> {
        self.shapes.take().unwrap_or_default()
    }

    pub fn light_as(&mut self, rect: RectF, radius: f32) {
        self.note(Shape { rect, radius, meant: true });
    }

    pub(crate) fn note(&mut self, s: Shape) {
        if let Some(list) = &mut self.shapes {
            list.push(s);
        }
    }

    pub(crate) fn set(&self, c: Rgba) {
        unsafe { self.brush.SetColor(&d2d_color(c)) }
    }

    pub fn round_rect(&mut self, r: RectF, radius: f32, c: Rgba) {
        self.note(Shape { rect: r, radius, meant: false });
        self.set(c);
        let rr = D2D1_ROUNDED_RECT { rect: d2d_rect(r), radiusX: radius, radiusY: radius };
        unsafe { self.ctx.FillRoundedRectangle(&rr, &self.brush) }
    }

    pub fn fill_rect(&mut self, r: RectF, c: Rgba) {
        self.set(c);
        unsafe { self.ctx.FillRectangle(&d2d_rect(r), &self.brush) }
    }

    pub fn fill_ellipse(&mut self, r: RectF, c: Rgba) {
        self.set(c);
        let (rx, ry) = (r.w / 2.0, r.h / 2.0);
        let e = D2D1_ELLIPSE { point: Vector2 { x: r.x + rx, y: r.y + ry }, radiusX: rx, radiusY: ry };
        unsafe { self.ctx.FillEllipse(&e, &self.brush) }
    }

    pub fn line(&mut self, from: Vector2, to: Vector2, width: f32, c: Rgba) {
        self.stroke(&[from, to], width, c);
    }

    pub fn round_rect_stroke(&mut self, r: RectF, radius: f32, width: f32, c: Rgba) {
        self.set(c);
        let half = width / 2.0;
        let rr = D2D1_ROUNDED_RECT {
            rect: d2d_rect(r.inset(half)),
            radiusX: (radius - half).max(0.0),
            radiusY: (radius - half).max(0.0),
        };
        unsafe { self.ctx.DrawRoundedRectangle(&rr, &self.brush, width, None) }
    }

    pub fn sheen(&mut self, r: RectF, radius: f32, c: Rgba, alpha: u8) {
        let Some(brush) = self.gradient(c, alpha, Vector2 { x: r.x, y: r.y }, Vector2 { x: r.x, y: r.y + r.h }) else {
            return;
        };
        let rr = D2D1_ROUNDED_RECT { rect: d2d_rect(r), radiusX: radius, radiusY: radius };
        unsafe { self.ctx.FillRoundedRectangle(&rr, &brush) }
    }

    pub fn push_clip(&mut self, r: RectF) {
        unsafe { self.ctx.PushAxisAlignedClip(&d2d_rect(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) }
    }

    pub fn pop_clip(&mut self) {
        unsafe { self.ctx.PopAxisAlignedClip() }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, c: Rgba) {
        self.note(Shape {
            rect: RectF { x: cx - radius, y: cy - radius, w: 2.0 * radius, h: 2.0 * radius },
            radius,
            meant: false,
        });
        self.set(c);
        let e = D2D1_ELLIPSE { point: Vector2 { x: cx, y: cy }, radiusX: radius, radiusY: radius };
        unsafe { self.ctx.FillEllipse(&e, &self.brush) }
    }

    pub fn progress(&mut self, r: RectF, value: f32, c: Rgba) {
        let track = Rgba(c.0, c.1, c.2, c.3 / 4);
        self.round_rect(r, r.h / 2.0, track);
        let w = (r.w * value.clamp(0.0, 1.0)).max(r.h.min(r.w));
        if value > 0.0 {
            self.round_rect(RectF { w, ..r }, r.h / 2.0, c);
        }
    }

    pub fn slider(&mut self, r: RectF, value: f32, c: Rgba) {
        let bar = RectF { y: r.y + r.h / 2.0 - 2.0, h: 4.0, ..r };
        self.progress(bar, value, c);
        let x = r.x + r.w * value.clamp(0.0, 1.0);
        self.circle(x, r.y + r.h / 2.0, (r.h / 2.0).min(8.0), self.theme.text);
    }
}
