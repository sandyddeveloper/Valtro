//! Compositor-animated music equalizer bars shown on the collapsed island.

use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::TimeSpan;
use windows::UI::Composition::{AnimationIterationBehavior, Compositor, ContainerVisual, SpriteVisual};
use windows::core::{HSTRING, Result};

use super::anim::CompositorAnimations;
use crate::config::Rgba;

const DURATIONS_MS: [i64; 4] = [820, 640, 960, 720];

/// Manages the 4 looping `SpriteVisual` equalizer bars animated on the GPU compositor.
pub struct EqualizerVisual {
    container: ContainerVisual,
    sprites: Vec<SpriteVisual>,
    active: bool,
}

impl EqualizerVisual {
    /// Creates an initially hidden equalizer bar container attached to the visual tree.
    pub fn new(c: &Compositor) -> Result<Self> {
        let container = c.CreateContainerVisual()?;
        container.SetIsVisible(false)?;
        Ok(Self { container, sprites: Vec::new(), active: false })
    }

    /// Returns the underlying compositor container visual.
    pub fn visual(&self) -> &ContainerVisual {
        &self.container
    }

    /// Updates position, height, scale, and color, or hides and stops animations when `None`.
    pub fn set_state(&mut self, c: &Compositor, place: Option<(f32, f32, f32, f32, Rgba)>) -> Result<()> {
        let Some((x, y, h, scale, col)) = place else {
            if self.active {
                for bar in &self.sprites {
                    bar.StopAnimation(&HSTRING::from("Scale.Y"))?;
                }
                self.container.SetIsVisible(false)?;
                self.active = false;
            }
            return Ok(());
        };
        while self.sprites.len() < DURATIONS_MS.len() {
            let bar = c.CreateSpriteVisual()?;
            self.container.Children()?.InsertAtTop(&bar)?;
            self.sprites.push(bar);
        }
        let (w, gap) = (3.0 * scale, 2.5 * scale);
        self.container.SetOffset(Vector3 { x, y, z: 0.0 })?;
        for (i, bar) in self.sprites.iter().enumerate() {
            bar.SetBrush(&c.CreateColorBrushWithColor(CompositorAnimations::color(col))?)?;
            bar.SetSize(Vector2 { x: w, y: h })?;
            bar.SetOffset(Vector3 { x: i as f32 * (w + gap), y: 0.0, z: 0.0 })?;
            bar.SetCenterPoint(Vector3 { x: w / 2.0, y: h / 2.0, z: 0.0 })?;
            if !self.active {
                let anim = c.CreateScalarKeyFrameAnimation()?;
                anim.InsertKeyFrame(0.0, 0.3)?;
                anim.InsertKeyFrame(0.5, 1.0)?;
                anim.InsertKeyFrame(1.0, 0.3)?;
                anim.SetDuration(TimeSpan { duration: DURATIONS_MS[i] * 10_000 })?;
                anim.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
                bar.StartAnimation(&HSTRING::from("Scale.Y"), &anim)?;
            }
        }
        self.container.SetIsVisible(true)?;
        self.active = true;
        Ok(())
    }
}
