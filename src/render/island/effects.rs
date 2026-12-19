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
}
