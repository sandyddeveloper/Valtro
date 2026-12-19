//! Concave curved shoulder corners for hanging notches and docks.

#[cfg(test)]
#[path = "shoulder_tests.rs"]
mod tests;

use std::f32::consts::FRAC_PI_2;

use windows::Foundation::Numerics::Vector2;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::UI::Composition::{CompositionBrush, CompositionPath, Compositor, ContainerVisual, SpriteVisual};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED};
use windows::Win32::Graphics::Direct2D::{ID2D1Factory, ID2D1Factory1, ID2D1Geometry};
use windows::Win32::System::WinRT::Graphics::Direct2D::{IGeometrySource2DInterop, IGeometrySource2DInterop_Impl};
use windows::core::{HSTRING, Interface, Ref, Result, implement};

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct GeometrySource {
    geo: ID2D1Geometry,
    pts: Vec<Vector2>,
}

impl IGeometrySource2D_Impl for GeometrySource_Impl {}

impl IGeometrySource2DInterop_Impl for GeometrySource_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.geo.clone())
    }

    fn TryGetGeometryUsingFactory(&self, factory: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        let f = factory.ok()?;
        polygon(f, &self.pts)
    }
}

fn polygon(factory: &ID2D1Factory, pts: &[Vector2]) -> Result<ID2D1Geometry> {
    unsafe {
        let geo = factory.CreatePathGeometry()?;
        let sink = geo.Open()?;
        sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLines(&pts[1..]);
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        geo.cast()
    }
}

/// Computes polygon vertices for a top-edge concave shoulder of radius `s`.
pub fn shoulder_points(s: f32, left: bool) -> Vec<Vector2> {
    const ARC_STEPS: usize = 24;
    let mirror = |x: f32| if left { x } else { s - x };
    let mut pts = vec![
        Vector2 { x: mirror(0.0), y: 0.0 },
        Vector2 { x: mirror(s), y: 0.0 },
        Vector2 { x: mirror(s), y: s },
    ];
    for i in 1..ARC_STEPS {
        let t = -FRAC_PI_2 * i as f32 / ARC_STEPS as f32;
        pts.push(Vector2 { x: mirror(s * t.cos()), y: s + s * t.sin() });
    }
    pts
}

/// Screen edge from which a hanging notch or dock originates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

/// Rotates shoulder geometry onto `edge`.
pub fn shoulder_piece(edge: Edge, s: f32, first: bool) -> Vec<Vector2> {
    let pts = shoulder_points(s, first);
    pts.into_iter()
        .map(|p| match edge {
            Edge::Top => p,
            Edge::Bottom => Vector2 { x: p.x, y: s - p.y },
            Edge::Left => Vector2 { x: p.y, y: p.x },
            Edge::Right => Vector2 { x: s - p.y, y: p.x },
        })
        .collect()
}

/// Normalized `(ax, ay)` placement weights for a shoulder relative to the body.
pub fn shoulder_corner(edge: Edge, first: bool) -> (f32, f32) {
    let end = if first { 0.0 } else { 1.0 };
    match edge {
        Edge::Top => (end, 0.0),
        Edge::Bottom => (end, 1.0),
        Edge::Left => (0.0, end),
        Edge::Right => (1.0, end),
    }
}

/// Computes the rounded body clip `(offset, size)` inside the island container.
pub fn body_clip(hang: Option<Edge>, size: Vector2, radius: f32, shoulder: f32) -> (Vector2, Vector2) {
    let (r, sh) = (radius, shoulder);
    let across = |len: f32| (len - 2.0 * sh).max(1.0);
    let v = |x: f32, y: f32| Vector2 { x, y };
    match hang {
        None => (v(sh, 0.0), v(across(size.x), size.y)),
        Some(Edge::Top) => (v(sh, -r), v(across(size.x), size.y + r)),
        Some(Edge::Bottom) => (v(sh, 0.0), v(across(size.x), size.y + r)),
        Some(Edge::Left) => (v(-r, sh), v(size.x + r, across(size.y))),
        Some(Edge::Right) => (v(0.0, sh), v(size.x + r, across(size.y))),
    }
}

fn build_path(factory: &ID2D1Factory1, pts: &[Vector2]) -> Result<CompositionPath> {
    let geo = polygon(&factory.cast()?, pts)?;
    let source: IGeometrySource2D = GeometrySource { geo, pts: pts.to_vec() }.into();
    CompositionPath::Create(&source)
}

struct Piece {
    root: ContainerVisual,
    backdrop: SpriteVisual,
    tint: SpriteVisual,
}

/// Pair of compositor corner visuals bound to an island's offset and size.
pub struct Shoulders {
    c: Compositor,
    factory: ID2D1Factory1,
    island: ContainerVisual,
    pieces: [Piece; 2],
    size_px: f32,
    edge: Edge,
}

impl Shoulders {
    /// Creates both shoulder visuals attached below `island` inside `parent`.
    pub fn new(c: &Compositor, factory: &ID2D1Factory1, parent: &ContainerVisual, island: &ContainerVisual) -> Result<Self> {
        let make_piece = || -> Result<Piece> {
            let root = c.CreateContainerVisual()?;
            root.SetIsVisible(false)?;
            let backdrop = c.CreateSpriteVisual()?;
            let tint = c.CreateSpriteVisual()?;
            for v in [&backdrop, &tint] {
                v.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
                root.Children()?.InsertAtTop(v)?;
            }
            parent.Children()?.InsertAtBottom(&root)?;
            Ok(Piece { root, backdrop, tint })
        };
        Ok(Self {
            c: c.clone(),
            factory: factory.clone(),
            island: island.clone(),
            pieces: [make_piece()?, make_piece()?],
            size_px: 0.0,
            edge: Edge::Top,
        })
    }

    /// Synchronizes backdrop and tint brushes with the parent island.
    pub fn set_brushes(&self, backdrop: &CompositionBrush, tint: Option<&CompositionBrush>) -> Result<()> {
        for p in &self.pieces {
            p.backdrop.SetBrush(backdrop)?;
            p.tint.SetBrush(tint)?;
        }
        Ok(())
    }

    /// Updates shoulder size and edge orientation (`0.0` hides them).
    pub fn set_size(&mut self, edge: Edge, s: f32) -> Result<()> {
        if s <= 0.0 {
            for p in &self.pieces {
                p.root.SetIsVisible(false)?;
            }
            self.size_px = 0.0;
            return Ok(());
        }
        if (s - self.size_px).abs() > 0.01 || edge != self.edge {
            const EXPR: &str = "Vector3(island.Offset.X + ax * (island.Size.X - s), island.Offset.Y + ay * (island.Size.Y - s), 0)";
            for (i, p) in self.pieces.iter().enumerate() {
                let first = i == 0;
                p.root.SetSize(Vector2 { x: s, y: s })?;
                let geo = self.c.CreatePathGeometryWithPath(&build_path(&self.factory, &shoulder_piece(edge, s, first))?)?;
                p.root.SetClip(&self.c.CreateGeometricClipWithGeometry(&geo)?)?;
                let (ax, ay) = shoulder_corner(edge, first);
                let anim = self.c.CreateExpressionAnimationWithExpression(&HSTRING::from(EXPR))?;
                anim.SetReferenceParameter(&HSTRING::from("island"), &self.island)?;
                anim.SetScalarParameter(&HSTRING::from("s"), s)?;
                anim.SetScalarParameter(&HSTRING::from("ax"), ax)?;
                anim.SetScalarParameter(&HSTRING::from("ay"), ay)?;
                p.root.StartAnimation(&HSTRING::from("Offset"), &anim)?;
            }
            self.size_px = s;
            self.edge = edge;
        }
        for p in &self.pieces {
            p.root.SetIsVisible(true)?;
        }
        Ok(())
    }
}
