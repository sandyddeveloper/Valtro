//! Shape springs, fade/slide/pop animations, hover highlights, and scrollbar overlays.

use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::TimeSpan;
use windows::core::{HSTRING, Result};

use super::IslandVisual;
use super::anim::CompositorAnimations as Anim;
use crate::config::Rgba;
use crate::layout::RectF;
use crate::render::shoulder::{Edge, body_clip};

const SEEN_IN_MS: i64 = 80;
const SEEN_OUT_MS: i64 = 250;
const HIGHLIGHT_FADE_MS: i64 = 120;
const POP_SCALE: f32 = 0.92;
const POP_IN_MS: i64 = 140;
const POP_OUT_MS: i64 = 120;
const SLIDE_FADE_MS: i64 = 200;

impl IslandVisual {
    pub fn set_seen(&mut self, seen: bool, animate: bool) -> Result<()> {
        if seen == self.seen {
            return Ok(());
        }
        self.seen = seen;
        let ms = if !animate { 1 } else if seen { SEEN_IN_MS } else { SEEN_OUT_MS };
        self.root.StartAnimation(&HSTRING::from("Opacity"), &Anim::fade(&self.dev_compositor, self.pace, if seen { 1.0 } else { 0.0 }, ms)?)
    }

    pub fn set_shape(&mut self, size: Vector2, offset: Vector2, radius: f32, hang: Option<Edge>, shoulder: f32, animate: bool) -> Result<()> {
        let r = Vector2 { x: radius, y: radius };
        let off3 = Vector3 { x: offset.x, y: offset.y, z: 0.0 };
        let (geo_off, geo_size) = body_clip(hang, size, radius, shoulder);
        self.shoulders.set_size(hang.unwrap_or(Edge::Top), if hang.is_some() { shoulder } else { 0.0 })?;
        let snap = std::mem::take(&mut self.snap_content);
        if self.content_from_island {
            let shrinks = animate && !snap && size.x * size.y < self.shape_size.x * self.shape_size.y;
            if shrinks {
                self.content_after = Some(off3);
            } else {
                self.content_after = None;
                self.anchor.InsertVector3(&HSTRING::from("at"), off3)?;
            }
        }
        self.shape_size = size;
        let c = &self.dev_compositor;
        if !animate {
            self.island.SetSize(size)?;
            self.island.SetOffset(off3)?;
            self.geometry.SetSize(geo_size)?;
            self.geometry.SetOffset(geo_off)?;
            self.geometry.SetCornerRadius(r)?;
            self.island.StartAnimation(&HSTRING::from("Size"), &Anim::at_once2(c, size)?)?;
            self.island.StartAnimation(&HSTRING::from("Offset"), &Anim::at_once3(c, off3)?)?;
            self.geometry.StartAnimation(&HSTRING::from("Size"), &Anim::at_once2(c, geo_size)?)?;
            self.geometry.StartAnimation(&HSTRING::from("Offset"), &Anim::at_once2(c, geo_off)?)?;
            return self.geometry.StartAnimation(&HSTRING::from("CornerRadius"), &Anim::at_once2(c, r)?);
        }
        let batch = Anim::begin_batch(c)?;
        self.island.StartAnimation(&HSTRING::from("Size"), &Anim::spring2(c, self.pace, size)?)?;
        self.island.StartAnimation(&HSTRING::from("Offset"), &Anim::spring3(c, self.pace, off3)?)?;
        self.geometry.StartAnimation(&HSTRING::from("Size"), &Anim::spring2(c, self.pace, geo_size)?)?;
        self.geometry.StartAnimation(&HSTRING::from("Offset"), &Anim::spring2(c, self.pace, geo_off)?)?;
        self.geometry.StartAnimation(&HSTRING::from("CornerRadius"), &Anim::spring2(c, self.pace, r)?)?;
        batch.End()?;
        Anim::notify_batch_done(&batch, self.hwnd)
    }

    pub fn set_highlight(&mut self, r: Option<RectF>, radius: f32, col: Rgba) -> Result<()> {
        self.highlight_fading(r, radius, col, true, HIGHLIGHT_FADE_MS)
    }

    pub fn set_highlight_now(&mut self, r: Option<RectF>, radius: f32, col: Rgba) -> Result<()> {
        self.highlight_fading(r, radius, col, false, HIGHLIGHT_FADE_MS)
    }

    pub fn set_hover(&mut self, r: Option<RectF>, radius: f32, col: Rgba, animate: bool) -> Result<()> {
        self.highlight_fading(r, radius, col, false, if animate { HIGHLIGHT_FADE_MS } else { 1 })
    }

    pub fn set_scrollbar(&self, r: Option<RectF>, radius: f32, col: Rgba, wake: bool, animate: bool) -> Result<()> {
        let c = &self.dev_compositor;
        let opacity = HSTRING::from("Opacity");
        let Some(r) = r else {
            return self.bar.StartAnimation(&opacity, &Anim::fade(c, self.pace, 0.0, if animate { HIGHLIGHT_FADE_MS } else { 1 })?);
        };
        let (off, size) = (Vector3 { x: r.x, y: r.y, z: 0.0 }, Vector2 { x: r.w, y: r.h });
        self.bar.SetBrush(&c.CreateColorBrushWithColor(Anim::color(col))?)?;
        self.bar_geo.SetCornerRadius(Vector2 { x: radius, y: radius })?;
        self.bar.SetOffset(off)?;
        self.bar.SetSize(size)?;
        self.bar.StartAnimation(&HSTRING::from("Offset"), &Anim::at_once3(c, off)?)?;
        self.bar.StartAnimation(&HSTRING::from("Size"), &Anim::at_once2(c, size)?)?;
        if wake {
            let ms = if animate { 1300 } else { 600 };
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, 1.0)?;
            a.InsertKeyFrame(if animate { 0.7 } else { 0.999 }, 1.0)?;
            a.InsertKeyFrame(1.0, 0.0)?;
            a.SetDuration(TimeSpan { duration: ms * 10_000 })?;
            self.bar.StartAnimation(&opacity, &a)?;
        }
        Ok(())
    }

    fn highlight_fading(&mut self, r: Option<RectF>, radius: f32, col: Rgba, glide: bool, fade_ms: i64) -> Result<()> {
        let c = &self.dev_compositor;
        let Some(r) = r else {
            if self.hl_on {
                self.hl_on = false;
                self.hl.StartAnimation(&HSTRING::from("Opacity"), &Anim::fade(c, self.pace, 0.0, fade_ms)?)?;
            }
            return Ok(());
        };
        self.hl.SetBrush(&c.CreateColorBrushWithColor(Anim::color(col))?)?;
        self.hl_geo.SetCornerRadius(Vector2 { x: radius, y: radius })?;
        let (off, size) = (Vector3 { x: r.x, y: r.y, z: 0.0 }, Vector2 { x: r.w, y: r.h });
        if self.hl_on && glide {
            self.hl.StartAnimation(&HSTRING::from("Offset"), &Anim::spring3(c, self.pace, off)?)?;
            self.hl.StartAnimation(&HSTRING::from("Size"), &Anim::spring2(c, self.pace, size)?)?;
        } else {
            self.hl.SetOffset(off)?;
            self.hl.SetSize(size)?;
            self.hl.StartAnimation(&HSTRING::from("Offset"), &Anim::at_once3(c, off)?)?;
            self.hl.StartAnimation(&HSTRING::from("Size"), &Anim::at_once2(c, size)?)?;
            if !self.hl_on {
                self.hl.StartAnimation(&HSTRING::from("Opacity"), &Anim::fade(c, self.pace, 1.0, fade_ms)?)?;
            }
            self.hl_on = true;
        }
        Ok(())
    }

    pub fn slide(&self, by: Vector2, opacity: f32, notify: bool) -> Result<()> {
        let c = &self.dev_compositor;
        let batch = Anim::begin_batch(c)?;
        self.root.StartAnimation(&HSTRING::from("Offset"), &Anim::spring3(c, self.pace, Vector3 { x: by.x, y: by.y, z: 0.0 })?)?;
        self.root.StartAnimation(&HSTRING::from("Opacity"), &Anim::fade(c, self.pace, opacity, SLIDE_FADE_MS)?)?;
        batch.End()?;
        if notify { Anim::notify_batch_done(&batch, self.hwnd)?; }
        Ok(())
    }

    pub fn pop(&self, origin: Vector2, open: bool) -> Result<()> {
        let c = &self.dev_compositor;
        self.root.SetCenterPoint(Vector3 { x: origin.x, y: origin.y, z: 0.0 })?;
        let small = Vector3 { x: POP_SCALE, y: POP_SCALE, z: 1.0 };
        if open {
            self.root.SetOpacity(0.0)?;
            self.root.SetScale(small)?;
            self.root.StartAnimation(&HSTRING::from("Scale"), &Anim::spring3(c, self.pace, Vector3 { x: 1.0, y: 1.0, z: 1.0 })?)?;
            self.root.StartAnimation(&HSTRING::from("Opacity"), &Anim::fade(c, self.pace, 1.0, POP_IN_MS)?)
        } else {
            self.root.StartAnimation(&HSTRING::from("Scale"), &Anim::spring3(c, self.pace, small)?)?;
            self.root.StartAnimation(&HSTRING::from("Opacity"), &Anim::fade(c, self.pace, 0.0, POP_OUT_MS)?)
        }
    }

    pub fn set_content_opacity(&self, v: f32) -> Result<()> {
        self.content.StopAnimation(&HSTRING::from("Opacity"))?;
        self.content.SetOpacity(v)
    }

    pub fn fade_content(&self, to: f32, duration_ms: i64, delay_ms: i64) -> Result<()> {
        let a = self.dev_compositor.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(1.0, to)?;
        a.SetDuration(TimeSpan { duration: duration_ms * 10_000 })?;
        a.SetDelayTime(TimeSpan { duration: delay_ms * 10_000 })?;
        self.content.StartAnimation(&HSTRING::from("Opacity"), &a)
    }

    /// Clears any root paper-fold transform/animations so the subtree sits cleanly at origin.
    pub fn reset_root_transform(&self) -> Result<()> {
        for prop in ["Offset", "Scale", "Opacity"] {
            let _ = self.root.StopAnimation(&HSTRING::from(prop));
        }
        self.root.SetOffset(Vector3::default())?;
        self.root.SetScale(Vector3 { x: 1.0, y: 1.0, z: 1.0 })?;
        self.root.SetOpacity(1.0)
    }

    /// Unfolds the wheel subtree out of the Top Pill cleanly on GPU compositor (~165ms).
    pub fn unfold_from_pill(&self, hub_px: Vector2, start_off: Vector2, target_off: Vector2, start_scale: Vector2, ms: i64) -> Result<()> {
        let c = &self.dev_compositor;
        let dur = TimeSpan { duration: ms.max(80) * 10_000 };
        let ease = c.CreateCubicBezierEasingFunction(Vector2 { x: 0.16, y: 0.92 }, Vector2 { x: 0.24, y: 1.0 })?;
        self.root.SetCenterPoint(Vector3 { x: hub_px.x, y: hub_px.y, z: 0.0 })?;
        self.root.SetOffset(Vector3 { x: start_off.x, y: start_off.y, z: 0.0 })?;
        self.root.SetScale(Vector3 { x: start_scale.x, y: start_scale.y, z: 1.0 })?;
        self.root.SetOpacity(0.0)?;

        let off = c.CreateVector3KeyFrameAnimation()?;
        off.InsertKeyFrameWithEasingFunction(0.0, Vector3 { x: start_off.x, y: start_off.y, z: 0.0 }, &ease)?;
        off.InsertKeyFrameWithEasingFunction(1.0, Vector3 { x: target_off.x, y: target_off.y, z: 0.0 }, &ease)?;
        off.SetDuration(dur)?;

        let sc = c.CreateVector3KeyFrameAnimation()?;
        sc.InsertKeyFrameWithEasingFunction(0.0, Vector3 { x: start_scale.x, y: start_scale.y, z: 1.0 }, &ease)?;
        sc.InsertKeyFrameWithEasingFunction(0.45, Vector3 { x: 0.84, y: 0.56, z: 1.0 }, &ease)?;
        sc.InsertKeyFrameWithEasingFunction(1.0, Vector3 { x: 1.0, y: 1.0, z: 1.0 }, &ease)?;
        sc.SetDuration(dur)?;

        let op = c.CreateScalarKeyFrameAnimation()?;
        op.InsertKeyFrame(0.0, 0.0)?;
        op.InsertKeyFrame(0.28, 0.90)?;
        op.InsertKeyFrame(1.0, 1.0)?;
        op.SetDuration(dur)?;

        let batch = Anim::begin_batch(c)?;
        self.root.StartAnimation(&HSTRING::from("Offset"), &off)?;
        self.root.StartAnimation(&HSTRING::from("Scale"), &sc)?;
        self.root.StartAnimation(&HSTRING::from("Opacity"), &op)?;
        batch.End()?;
        Anim::notify_batch_done(&batch, self.hwnd)
    }

    /// Paper-folds the wheel & active modal vertically and glides straight into the Pill (~185ms).
    pub fn fold_into_pill(&self, hub_px: Vector2, start_off: Vector2, end_off: Vector2, end_scale: Vector2, ms: i64) -> Result<()> {
        let c = &self.dev_compositor;
        let dur = TimeSpan { duration: ms.max(80) * 10_000 };
        let ease_in = c.CreateCubicBezierEasingFunction(Vector2 { x: 0.42, y: 0.0 }, Vector2 { x: 0.20, y: 1.0 })?;
        self.root.SetCenterPoint(Vector3 { x: hub_px.x, y: hub_px.y, z: 0.0 })?;
        self.root.SetOffset(Vector3 { x: start_off.x, y: start_off.y, z: 0.0 })?;
        self.root.SetScale(Vector3 { x: 1.0, y: 1.0, z: 1.0 })?;
        self.root.SetOpacity(1.0)?;

        let dx = end_off.x - start_off.x;
        let dy = end_off.y - start_off.y;
        let off = c.CreateVector3KeyFrameAnimation()?;
        off.InsertKeyFrame(0.0, Vector3 { x: start_off.x, y: start_off.y, z: 0.0 })?;
        off.InsertKeyFrameWithEasingFunction(0.28, Vector3 { x: start_off.x + dx * 0.20, y: start_off.y + dy * 0.20, z: 0.0 }, &ease_in)?;
        off.InsertKeyFrameWithEasingFunction(0.86, Vector3 { x: end_off.x, y: end_off.y, z: 0.0 }, &ease_in)?;
        off.InsertKeyFrame(1.0, Vector3 { x: end_off.x, y: end_off.y, z: 0.0 })?;
        off.SetDuration(dur)?;

        let sc = c.CreateVector3KeyFrameAnimation()?;
        sc.InsertKeyFrame(0.0, Vector3 { x: 1.0, y: 1.0, z: 1.0 })?;
        // Crease fast on Y like paper folding shut before gliding up as a compact pill sliver.
        sc.InsertKeyFrameWithEasingFunction(0.35, Vector3 { x: 0.74, y: 0.34, z: 1.0 }, &ease_in)?;
        sc.InsertKeyFrameWithEasingFunction(0.76, Vector3 { x: (end_scale.x * 1.18).min(0.40), y: (end_scale.y * 1.45).min(0.16), z: 1.0 }, &ease_in)?;
        sc.InsertKeyFrame(1.0, Vector3 { x: end_scale.x, y: end_scale.y, z: 1.0 })?;
        sc.SetDuration(dur)?;

        let op = c.CreateScalarKeyFrameAnimation()?;
        op.InsertKeyFrame(0.0, 1.0)?;
        op.InsertKeyFrame(0.66, 0.90)?;
        op.InsertKeyFrame(0.88, 0.42)?;
        op.InsertKeyFrame(1.0, 0.0)?;
        op.SetDuration(dur)?;

        let batch = Anim::begin_batch(c)?;
        self.root.StartAnimation(&HSTRING::from("Offset"), &off)?;
        self.root.StartAnimation(&HSTRING::from("Scale"), &sc)?;
        self.root.StartAnimation(&HSTRING::from("Opacity"), &op)?;
        batch.End()?;
        Anim::notify_batch_done(&batch, self.hwnd)
    }

    /// Subtle elastic merge pulse on the Top Pill when the folded wheel lands inside it.
    pub fn pulse_merge(&self, size_px: Vector2) -> Result<()> {
        let c = &self.dev_compositor;
        self.root.SetCenterPoint(Vector3 { x: size_px.x * 0.5, y: size_px.y * 0.5, z: 0.0 })?;
        let sc = c.CreateVector3KeyFrameAnimation()?;
        sc.InsertKeyFrame(0.0, Vector3 { x: 1.0, y: 1.0, z: 1.0 })?;
        sc.InsertKeyFrame(0.35, Vector3 { x: 1.06, y: 1.09, z: 1.0 })?;
        sc.InsertKeyFrame(1.0, Vector3 { x: 1.0, y: 1.0, z: 1.0 })?;
        sc.SetDuration(TimeSpan { duration: 145 * 10_000 })?;
        self.root.StartAnimation(&HSTRING::from("Scale"), &sc)
    }
}
