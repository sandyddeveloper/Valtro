//! GPU-tracked unclipped outer-edge ambient cap (`FrostCap`) sitting directly
//! above `island`'s top border so sculpted snow/blossoms overflow the pill rim.

use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::UI::Composition::{
    CompositionDrawingSurface, CompositionPropertySet, CompositionStretch, Compositor,
    ContainerVisual, ExpressionAnimation, SpriteVisual,
};
use windows::core::{HSTRING, Result};

use crate::config::{AmbientEffect, Theme};
use crate::layout::RectF;
use crate::render::device::RenderDevice;
use crate::render::snow::{SnowSpec, WinterSnow};
use crate::ui::painter::{TextCache, draw_on};

const OVERLAP_DIP: f32 = 9.5;

/// Manages an unclipped sibling `SpriteVisual` anchored above `island.Offset.Y`.
pub struct FrostCap {
    visual: SpriteVisual,
    props: CompositionPropertySet,
    _off_expr: ExpressionAnimation,
    _scale_expr: ExpressionAnimation,
    _alpha_expr: ExpressionAnimation,
    surface: Option<CompositionDrawingSurface>,
    drawn_w: f32,
    drawn_h: f32,
    visible: bool,
}

impl FrostCap {
    /// Creates an initially hidden `SpriteVisual` above `island` in `root`.
    pub fn new(c: &Compositor, root: &ContainerVisual, island: &ContainerVisual) -> Result<Self> {
        let visual = c.CreateSpriteVisual()?;
        visual.SetIsVisible(false)?;
        visual.SetCenterPoint(Vector3::default())?;
        root.Children()?.InsertAtTop(&visual)?;

        let props = c.CreatePropertySet()?;
        props.InsertScalar(&HSTRING::from("peek"), 0.0)?;
        props.InsertScalar(&HSTRING::from("w"), 1.0)?;

        let off_expr = c.CreateExpressionAnimationWithExpression(&HSTRING::from(
            "Vector3(island.Offset.X, island.Offset.Y - props.peek, 0)",
        ))?;
        off_expr.SetReferenceParameter(&HSTRING::from("island"), island)?;
        off_expr.SetReferenceParameter(&HSTRING::from("props"), &props)?;
        visual.StartAnimation(&HSTRING::from("Offset"), &off_expr)?;

        let scale_expr = c.CreateExpressionAnimationWithExpression(&HSTRING::from(
            "Vector3(island.Size.X / props.w, 1, 1)",
        ))?;
        scale_expr.SetReferenceParameter(&HSTRING::from("island"), island)?;
        scale_expr.SetReferenceParameter(&HSTRING::from("props"), &props)?;
        visual.StartAnimation(&HSTRING::from("Scale"), &scale_expr)?;

        let alpha_expr = c.CreateExpressionAnimationWithExpression(&HSTRING::from("island.Opacity"))?;
        alpha_expr.SetReferenceParameter(&HSTRING::from("island"), island)?;
        visual.StartAnimation(&HSTRING::from("Opacity"), &alpha_expr)?;

        Ok(Self {
            visual,
            props,
            _off_expr: off_expr,
            _scale_expr: scale_expr,
            _alpha_expr: alpha_expr,
            surface: None,
            drawn_w: 0.0,
            drawn_h: 0.0,
            visible: false,
        })
    }

    /// Repaints the unclipped outer-edge cap or hides the sprite when `spec` is `None`.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        dev: &RenderDevice,
        scale: f32,
        width_px: f32,
        theme: &Theme,
        text: &TextCache,
        spec: Option<SnowSpec>,
        now_ms: u64,
    ) -> Result<()> {
        let Some(s) = spec.filter(|s| s.outer_cap && s.effect != AmbientEffect::Embers) else {
            if self.visible {
                self.visual.SetIsVisible(false)?;
                self.visible = false;
            }
            return Ok(());
        };
        let peek_dip = WinterSnow::outer_peek_dip(s);
        let cap_h_dip = peek_dip + OVERLAP_DIP;
        let w_px = width_px.max(1.0).round();
        let h_px = (cap_h_dip * scale).ceil().max(1.0);
        let peek_px = peek_dip * scale;

        if self.surface.is_none() || (w_px - self.drawn_w).abs() > 0.5 || (h_px - self.drawn_h).abs() > 0.5 {
            let surf = dev.create_surface(w_px, h_px)?;
            let brush = dev.compositor.CreateSurfaceBrushWithSurface(&surf)?;
            brush.SetStretch(CompositionStretch::None)?;
            brush.SetHorizontalAlignmentRatio(0.0)?;
            brush.SetVerticalAlignmentRatio(0.0)?;
            self.visual.SetBrush(&brush)?;
            self.visual.SetSize(Vector2 { x: w_px, y: h_px })?;
            self.surface = Some(surf);
            self.drawn_w = w_px;
            self.drawn_h = h_px;
        }
        self.props.InsertScalar(&HSTRING::from("peek"), peek_px)?;
        self.props.InsertScalar(&HSTRING::from("w"), w_px)?;

        if let Some(surf) = &self.surface {
            let canvas = RectF { x: 0.0, y: 0.0, w: w_px / scale, h: cap_h_dip };
            draw_on(surf, &dev.dwrite, text, theme, scale, |p| WinterSnow::paint_outer_cap(p, canvas, s, now_ms))?;
        }
        if !self.visible {
            self.visual.SetIsVisible(true)?;
            self.visible = true;
        }
        Ok(())
    }
}
