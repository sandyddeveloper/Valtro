//! Per-dock ambient weather state, accumulation, hover melt, and outer-cap padding.

use crate::config::{AmbientEffect, TaskbarCfg};
use crate::layout::RectI;
use crate::render::snow::{SnowSpec, WinterSnow};
use crate::taskbar::geometry::Side;

const PAD_CAP_DIP: f32 = 12.0;

#[derive(Clone, Copy, Debug)]
pub struct DockSnow {
    pub enabled: bool,
    pub effect: AmbientEffect,
    pub wind: f32,
    pub density: f32,
    pub hover_x: Option<f32>,
    pub acc: f32,
}

impl DockSnow {
    pub fn from_cfg(cfg: &TaskbarCfg) -> Self {
        Self {
            enabled: cfg.snow,
            effect: cfg.effect,
            wind: cfg.snow_wind,
            density: cfg.snow_density,
            hover_x: None,
            acc: 0.65,
        }
    }

    pub fn sync_cfg(&mut self, cfg: &TaskbarCfg) {
        self.enabled = cfg.snow;
        self.effect = cfg.effect;
        self.wind = cfg.snow_wind;
        self.density = cfg.snow_density;
        if !self.enabled {
            self.acc = 0.65;
        }
    }

    pub fn step(&mut self, dt_s: f32) {
        WinterSnow::step_accumulation(&mut self.acc, self.enabled, self.hover_x.is_some(), dt_s);
    }

    /// Extra top pixels reserved on the bar HWND so outer-edge snow peeks above the dock border.
    pub fn pad_px(self, dock: RectI, monitor: RectI, scale: f32) -> i32 {
        if !self.enabled || self.effect == AmbientEffect::Embers {
            return 0;
        }
        let want = (PAD_CAP_DIP * scale).ceil() as i32;
        want.min((dock.top - monitor.top).max(0))
    }

    pub fn padded_window(self, dock: RectI, monitor: RectI, scale: f32) -> RectI {
        RectI { top: dock.top - self.pad_px(dock, monitor, scale), ..dock }
    }

    pub fn content_pad_px(self, scale: f32) -> f32 {
        if self.enabled && self.effect != AmbientEffect::Embers { (PAD_CAP_DIP * scale).ceil() } else { 0.0 }
    }

    pub fn uses_outer_cap(self, dock: RectI, monitor: RectI, scale: f32) -> bool {
        self.enabled && self.effect != AmbientEffect::Embers && self.pad_px(dock, monitor, scale) >= (3.5 * scale).round() as i32
    }

    pub fn spec(self, side: Side, radius: f32, outer_cap: bool) -> SnowSpec {
        SnowSpec {
            cap_h: if side.is_vertical() { 4.8 } else { 6.6 },
            corner_r: radius,
            frost_corners: radius > 0.0,
            density: 1.15 * self.density,
            effect: self.effect,
            wind: self.wind,
            hover_x: self.hover_x,
            accumulation: self.acc,
            outer_cap,
            flat_top: side == Side::Top,
        }
    }
}
