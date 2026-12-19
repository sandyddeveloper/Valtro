//! Compositor spring, keyframe, and fade animation factory helpers.

use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::{IReference, TimeSpan, TypedEventHandler};
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionBatchTypes, Compositor, ScalarKeyFrameAnimation,
    SpringVector2NaturalMotionAnimation, SpringVector3NaturalMotionAnimation,
    Vector2KeyFrameAnimation, Vector3KeyFrameAnimation,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::Result;

use crate::config::Rgba;
use crate::events::WM_APP_ANIM_DONE;

const SPRING_DAMPING: f32 = 0.82;
const SPRING_PERIOD_100NS: i64 = 450_000;
const AT_ONCE: TimeSpan = TimeSpan { duration: 10_000 };

/// Factory for Windows.UI.Composition animations scaled by an island's animation pace.
pub struct CompositorAnimations;

impl CompositorAnimations {
    /// Converts an RGBA tuple into a WinRT `Color`.
    pub fn color(c: Rgba) -> Color {
        Color { A: c.3, R: c.0, G: c.1, B: c.2 }
    }

    /// Instantaneous 2D keyframe animation to override any active spring.
    pub fn at_once2(c: &Compositor, v: Vector2) -> Result<Vector2KeyFrameAnimation> {
        let a = c.CreateVector2KeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, v)?;
        a.InsertKeyFrame(1.0, v)?;
        a.SetDuration(AT_ONCE)?;
        Ok(a)
    }

    /// Instantaneous 3D keyframe animation to override any active spring.
    pub fn at_once3(c: &Compositor, v: Vector3) -> Result<Vector3KeyFrameAnimation> {
        let a = c.CreateVector3KeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, v)?;
        a.InsertKeyFrame(1.0, v)?;
        a.SetDuration(AT_ONCE)?;
        Ok(a)
    }

    /// Natural under-damped 2D spring animation.
    pub fn spring2(c: &Compositor, pace: f32, v: Vector2) -> Result<SpringVector2NaturalMotionAnimation> {
        let a = c.CreateSpringVector2Animation()?;
        a.SetFinalValue(&IReference::from(v))?;
        a.SetDampingRatio(SPRING_DAMPING)?;
        a.SetPeriod(TimeSpan { duration: (SPRING_PERIOD_100NS as f32 * pace) as i64 })?;
        Ok(a)
    }

    /// Natural under-damped 3D spring animation.
    pub fn spring3(c: &Compositor, pace: f32, v: Vector3) -> Result<SpringVector3NaturalMotionAnimation> {
        let a = c.CreateSpringVector3Animation()?;
        a.SetFinalValue(&IReference::from(v))?;
        a.SetDampingRatio(SPRING_DAMPING)?;
        a.SetPeriod(TimeSpan { duration: (SPRING_PERIOD_100NS as f32 * pace) as i64 })?;
        Ok(a)
    }

    /// Linear scalar fade animation scaled by `pace`.
    pub fn fade(c: &Compositor, pace: f32, to: f32, ms: i64) -> Result<ScalarKeyFrameAnimation> {
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(1.0, to)?;
        a.SetDuration(TimeSpan { duration: ((ms as f32 * pace) as i64).max(1) * 10_000 })?;
        Ok(a)
    }

    /// Hooks a scoped animation batch completion to post `WM_APP_ANIM_DONE` to `hwnd`.
    pub fn notify_batch_done(batch: &windows::UI::Composition::CompositionScopedBatch, hwnd: isize) -> Result<()> {
        batch.Completed(&TypedEventHandler::new(move |_, _| {
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_APP_ANIM_DONE, WPARAM(0), LPARAM(0));
            }
            Ok(())
        }))?;
        Ok(())
    }

    /// Begins a scoped animation batch.
    pub fn begin_batch(c: &Compositor) -> Result<windows::UI::Composition::CompositionScopedBatch> {
        c.CreateScopedBatch(CompositionBatchTypes::Animation)
    }
}
