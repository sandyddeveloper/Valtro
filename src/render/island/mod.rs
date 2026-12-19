//! Hardware-composited visual tree for the Dynamic Island and glass dock bars.

pub mod anim;
pub mod bars;
mod effects;
mod frost;
#[cfg(test)]
mod tests;

use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBrush, CompositionDrawingSurface, CompositionPropertySet, CompositionRoundedRectangleGeometry, CompositionStretch, Compositor,
    ContainerVisual, SpriteVisual,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::core::{HSTRING, Interface, Result};

use self::anim::CompositorAnimations as Anim;
use self::bars::EqualizerVisual;
use crate::config::{Backdrop, Rgba, Theme};
use crate::render::device::RenderDevice;
use self::frost::FrostCap;
use crate::render::shoulder::Shoulders;

/// Encapsulates the Windows.UI.Composition tree, spring animations, glass brushes, and surface.
pub struct IslandVisual {
    _target: DesktopWindowTarget,
    pub(super) root: ContainerVisual,
    pub(super) island: ContainerVisual,
    pub(super) geometry: CompositionRoundedRectangleGeometry,
    backdrop: SpriteVisual,
    tint: SpriteVisual,
    pub(super) content: SpriteVisual,
    pub(super) hl: SpriteVisual,
    pub(super) hl_geo: CompositionRoundedRectangleGeometry,
    pub(super) hl_on: bool,
    pub(super) bar: SpriteVisual,
    pub(super) bar_geo: CompositionRoundedRectangleGeometry,
    pub(super) seen: bool,
    surface: CompositionDrawingSurface,
    equalizer: EqualizerVisual,
    pub(super) hwnd: isize,
    pub(super) dev_compositor: Compositor,
    pub(super) shoulders: Shoulders,
    frost: FrostCap,
    pub(super) anchor: CompositionPropertySet,
    pub(super) content_from_island: bool,
    pub(super) content_after: Option<Vector3>,
    pub(super) snap_content: bool,
    pub(super) shape_size: Vector2,
    pub(super) pace: f32,
}

impl IslandVisual {
    pub fn new(dev: &RenderDevice, hwnd: HWND) -> Result<Self> {
        Self::build(dev, hwnd, true)
    }

    pub fn beneath(dev: &RenderDevice, hwnd: HWND) -> Result<Self> {
        Self::build(dev, hwnd, false)
    }

    fn build(dev: &RenderDevice, hwnd: HWND, topmost: bool) -> Result<Self> {
        let c = &dev.compositor;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, topmost)? };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        target.SetRoot(&root)?;

        let island = c.CreateContainerVisual()?;
        let geometry = c.CreateRoundedRectangleGeometry()?;
        island.SetClip(&c.CreateGeometricClipWithGeometry(&geometry)?)?;
        root.Children()?.InsertAtTop(&island)?;

        let full = Vector2 { x: 1.0, y: 1.0 };
        let backdrop = c.CreateSpriteVisual()?;
        backdrop.SetRelativeSizeAdjustment(full)?;
        let tint = c.CreateSpriteVisual()?;
        tint.SetRelativeSizeAdjustment(full)?;
        let content = c.CreateSpriteVisual()?;
        let (hl_layer, hl, hl_geo) = Self::clipped_overlay(c, "hl")?;
        let (bar_layer, bar, bar_geo) = Self::clipped_overlay(c, "bar")?;
        let equalizer = EqualizerVisual::new(c)?;

        let kids = island.Children()?;
        kids.InsertAtTop(&backdrop)?;
        kids.InsertAtTop(&tint)?;
        kids.InsertAtTop(&hl_layer)?;
        kids.InsertAtTop(&content)?;
        kids.InsertAtTop(equalizer.visual())?;
        kids.InsertAtTop(&bar_layer)?;

        let surface = dev.create_surface(1.0, 1.0)?;
        Self::bind_surface(c, &content, &surface)?;

        let shoulders = Shoulders::new(c, &dev.d2d_factory, &root, &island)?;
        let frost = FrostCap::new(c, &root, &island)?;
        let anchor = c.CreatePropertySet()?;
        anchor.InsertVector3(&HSTRING::from("at"), Vector3::default())?;
        let pin = c.CreateExpressionAnimationWithExpression(&HSTRING::from("anchor.at - island.Offset"))?;
        pin.SetReferenceParameter(&HSTRING::from("island"), &island)?;
        pin.SetReferenceParameter(&HSTRING::from("anchor"), &anchor)?;
        content.StartAnimation(&HSTRING::from("Offset"), &pin)?;
        hl_layer.StartAnimation(&HSTRING::from("Offset"), &pin)?;
        bar_layer.StartAnimation(&HSTRING::from("Offset"), &pin)?;

        Ok(Self {
            _target: target,
            root,
            island,
            geometry,
            backdrop,
            tint,
            content,
            hl,
            hl_geo,
            hl_on: false,
            bar,
            bar_geo,
            seen: true,
            surface,
            equalizer,
            hwnd: hwnd.0 as isize,
            dev_compositor: c.clone(),
            shoulders,
            frost,
            anchor,
            content_from_island: false,
            content_after: None,
            snap_content: false,
            shape_size: Vector2::default(),
            pace: 1.0,
        })
    }

    fn clipped_overlay(c: &Compositor, param: &str) -> Result<(ContainerVisual, SpriteVisual, CompositionRoundedRectangleGeometry)> {
        let layer = c.CreateContainerVisual()?;
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetOpacity(0.0)?;
        let geo = c.CreateRoundedRectangleGeometry()?;
        sprite.SetClip(&c.CreateGeometricClipWithGeometry(&geo)?)?;
        let follow = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("{param}.Size")))?;
        follow.SetReferenceParameter(&HSTRING::from(param), &sprite)?;
        geo.StartAnimation(&HSTRING::from("Size"), &follow)?;
        layer.Children()?.InsertAtTop(&sprite)?;
        Ok((layer, sprite, geo))
    }

    fn bind_surface(c: &Compositor, content: &SpriteVisual, surface: &CompositionDrawingSurface) -> Result<()> {
        let brush = c.CreateSurfaceBrushWithSurface(surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        content.SetBrush(&brush)
    }

    pub fn content_from_island(&mut self) { self.content_from_island = true; }
    pub fn snap_content_next_shape(&mut self) { self.snap_content = true; }
    pub fn set_pace(&mut self, pace: f32) { self.pace = pace.clamp(0.25, 4.0); }
    pub fn set_visible(&self, visible: bool) -> Result<()> { self.root.SetIsVisible(visible) }
    pub fn is_seen(&self) -> bool { self.seen }
    pub fn content_surface(&self) -> &CompositionDrawingSurface { &self.surface }

    /// Repaints or hides the unclipped outer-edge ambient cap floating above the pill top border.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_frost(
        &mut self,
        dev: &RenderDevice,
        scale: f32,
        width_px: f32,
        theme: &Theme,
        text: &crate::ui::painter::TextCache,
        spec: Option<crate::render::snow::SnowSpec>,
        now_ms: u64,
    ) -> Result<()> {
        self.frost.paint(dev, scale, width_px, theme, text, spec, now_ms)
    }

    pub fn settle_content(&mut self) -> Result<()> {
        match self.content_after.take() {
            Some(at) => self.anchor.InsertVector3(&HSTRING::from("at"), at),
            None => Ok(()),
        }
    }

    pub fn set_theme(&mut self, t: &Theme) -> Result<()> {
        let c = &self.dev_compositor;
        match t.backdrop {
            Backdrop::Glass if !super::transparency_enabled() => {
                let tint: CompositionBrush = c.CreateColorBrushWithColor(Anim::color(super::glass_tint(t.tint, t.chosen)))?.cast()?;
                self.backdrop.SetBrush(None::<&CompositionBrush>)?;
                self.tint.SetBrush(&tint)?;
                self.shoulders.set_brushes(&tint, None)
            }
            Backdrop::Glass => {
                let back: CompositionBrush = c.CreateHostBackdropBrush()?.cast()?;
                let tint: CompositionBrush = c.CreateColorBrushWithColor(Anim::color(t.tint))?.cast()?;
                self.backdrop.SetBrush(&back)?;
                self.tint.SetBrush(&tint)?;
                self.shoulders.set_brushes(&back, Some(&tint))
            }
            Backdrop::Solid => {
                let back: CompositionBrush = c.CreateColorBrushWithColor(Anim::color(t.tint))?.cast()?;
                self.backdrop.SetBrush(&back)?;
                self.tint.SetBrush(None::<&CompositionBrush>)?;
                self.shoulders.set_brushes(&back, None)
            }
        }
    }

    pub fn set_bars(&mut self, place: Option<(f32, f32, f32, f32, Rgba)>) -> Result<()> {
        self.equalizer.set_state(&self.dev_compositor, place)
    }

    pub fn resize_content(&mut self, dev: &RenderDevice, w: f32, h: f32) -> Result<()> {
        self.surface = dev.create_surface(w, h)?;
        Self::bind_surface(&self.dev_compositor, &self.content, &self.surface)?;
        self.content.SetSize(Vector2 { x: w, y: h })
    }
}
