//! Pure monitor-relative island geometry: pixel rectangles, DIP bounds, and corner radii.

#[cfg(test)]
mod tests;

use crate::config::{IslandCfg, Shape};

/// Integer screen-space rectangle in physical pixels (right/bottom exclusive).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectI {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub fn union(&self, other: &RectI) -> RectI {
        RectI {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// Float rectangle in DIPs relative to the island content origin.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn inset(&self, d: f32) -> RectF {
        RectF {
            x: self.x + d,
            y: self.y + d,
            w: (self.w - 2.0 * d).max(0.0),
            h: (self.h - 2.0 * d).max(0.0),
        }
    }

    /// Centers a `px_w x px_h` bitmap at 1:1 device pixels snapped to whole pixels.
    pub fn centred_pixels(&self, px_w: u32, px_h: u32, scale: f32) -> RectF {
        let (w, h) = (px_w as f32 / scale, px_h as f32 / scale);
        let snap = |v: f32| (v * scale).round() / scale;
        RectF {
            x: snap(self.x + (self.w - w) / 2.0),
            y: snap(self.y + (self.h - h) / 2.0),
            w,
            h,
        }
    }
}

/// Active size state of the Dynamic Island.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SizeClass {
    Slim,
    Idle,
    Collapsed,
    Music,
    Level,
    Popup,
    Expanded,
}

impl SizeClass {
    pub const ALL: [SizeClass; 7] = [
        SizeClass::Slim, SizeClass::Idle, SizeClass::Collapsed, SizeClass::Music,
        SizeClass::Level, SizeClass::Popup, SizeClass::Expanded,
    ];

    pub fn is_popup(self) -> bool {
        matches!(self, SizeClass::Level | SizeClass::Popup)
    }
}

const LEVEL_SIZE: (f32, f32) = (230.0, 38.0);
const POPUP_SIZE: (f32, f32) = (380.0, 60.0);
const IDLE_WIDTH: f32 = 148.0;
const IDLE_HEIGHT: f32 = 30.0;
const RESERVE_GAP_DIP: f32 = 4.0;
pub const MUSIC_TITLE_W: f32 = 150.0;
pub const OPEN_WIDTH_MIN: f32 = 520.0;
pub const SLIM_H_MIN: f32 = 2.0;
pub const SLIM_H_MAX: f32 = 12.0;
pub const SHOULDER_DIP: f32 = 12.0;

/// Encapsulates island sizing, placement, work-area reservation, and radius rules.
pub struct IslandLayout;

impl IslandLayout {
    pub fn size_dip(cfg: &IslandCfg, size: SizeClass) -> (f32, f32) {
        match size {
            SizeClass::Slim => (cfg.slim_w, cfg.slim_h.clamp(SLIM_H_MIN, SLIM_H_MAX)),
            SizeClass::Idle => {
                let scale = cfg.clock_scale();
                let shoulders = 2.0 * Self::shoulder_dip(cfg, size);
                if scale <= 1.0 {
                    ((IDLE_WIDTH + shoulders).min(cfg.collapsed_w), IDLE_HEIGHT.min(cfg.collapsed_h))
                } else {
                    let w = (IDLE_WIDTH * scale + shoulders).min(cfg.expanded_w.max(OPEN_WIDTH_MIN));
                    let h = (IDLE_HEIGHT * scale).min(cfg.expanded_h);
                    (w, h)
                }
            }
            SizeClass::Collapsed => (cfg.collapsed_w, cfg.collapsed_h),
            SizeClass::Music => ((cfg.collapsed_w + MUSIC_TITLE_W).min(cfg.expanded_w.max(OPEN_WIDTH_MIN)), cfg.collapsed_h),
            SizeClass::Level | SizeClass::Popup => {
                let (w, h) = if size == SizeClass::Level { LEVEL_SIZE } else { POPUP_SIZE };
                ((w + 2.0 * Self::shoulder_dip(cfg, size)).min(cfg.expanded_w), h)
            }
            SizeClass::Expanded => (cfg.expanded_w.max(OPEN_WIDTH_MIN), cfg.expanded_h),
        }
    }

    pub fn rect_for(monitor: RectI, scale: f32, cfg: &IslandCfg, size: SizeClass, w_dip: f32, h_dip: f32) -> RectI {
        let w = (w_dip * scale).round() as i32;
        let h = (h_dip * scale).round() as i32;
        let top = match (cfg.shape, size) {
            (_, SizeClass::Slim) | (Shape::Hanging, _) => monitor.top,
            (Shape::Floating, _) => monitor.top + (cfg.top_offset * scale).round() as i32,
        };
        let left = monitor.left + (monitor.width() - w) / 2;
        RectI { left, top, right: left + w, bottom: top + h }
    }

    pub fn rect(monitor: RectI, scale: f32, cfg: &IslandCfg, size: SizeClass) -> RectI {
        let (w_dip, h_dip) = Self::size_dip(cfg, size);
        Self::rect_for(monitor, scale, cfg, size, w_dip, h_dip)
    }

    pub fn below_top_bar(screen: RectI, work: RectI, clear: i32) -> RectI {
        let held = work.top - screen.top;
        if held > 0 && held <= screen.height() / 4 {
            RectI { top: work.top + clear, ..screen }
        } else {
            screen
        }
    }

    pub fn reserved_strip(monitor: RectI, scale: f32, cfg: &IslandCfg) -> RectI {
        let closed = Self::rect(monitor, scale, cfg, SizeClass::Collapsed);
        RectI { bottom: closed.bottom + (RESERVE_GAP_DIP * scale).round() as i32, ..monitor }
    }

    pub fn island_space(screen: RectI, work: Option<RectI>, clear: i32, keeping_room: bool) -> RectI {
        match work {
            Some(w) if !keeping_room => Self::below_top_bar(screen, w, clear),
            _ => screen,
        }
    }

    pub fn frame_rect(monitor: RectI, scale: f32, cfg: &IslandCfg) -> RectI {
        SizeClass::ALL
            .iter()
            .map(|s| Self::rect(monitor, scale, cfg, *s))
            .reduce(|a, b| a.union(&b))
            .unwrap_or_default()
    }

    pub fn shoulder_dip(cfg: &IslandCfg, size: SizeClass) -> f32 {
        match (cfg.shape, size) {
            (Shape::Hanging, SizeClass::Slim) | (Shape::Floating, _) => 0.0,
            (Shape::Hanging, _) => SHOULDER_DIP,
        }
    }

    pub fn corner_radius(cfg: &IslandCfg, size: SizeClass, scale: f32) -> f32 {
        let (_, h) = Self::size_dip(cfg, size);
        let r = match size {
            SizeClass::Slim | SizeClass::Idle | SizeClass::Collapsed | SizeClass::Music => cfg.radius_collapsed,
            SizeClass::Level | SizeClass::Popup | SizeClass::Expanded => cfg.radius_expanded,
        };
        r.min(h / 2.0) * scale
    }
}

pub fn island_size_dip(cfg: &IslandCfg, size: SizeClass) -> (f32, f32) { IslandLayout::size_dip(cfg, size) }
pub fn island_rect(monitor: RectI, scale: f32, cfg: &IslandCfg, size: SizeClass) -> RectI { IslandLayout::rect(monitor, scale, cfg, size) }
pub fn island_rect_for(monitor: RectI, scale: f32, cfg: &IslandCfg, size: SizeClass, w_dip: f32, h_dip: f32) -> RectI { IslandLayout::rect_for(monitor, scale, cfg, size, w_dip, h_dip) }
pub fn below_top_bar(screen: RectI, work: RectI, clear: i32) -> RectI { IslandLayout::below_top_bar(screen, work, clear) }
pub fn reserved_strip(monitor: RectI, scale: f32, cfg: &IslandCfg) -> RectI { IslandLayout::reserved_strip(monitor, scale, cfg) }
pub fn island_space(screen: RectI, work: Option<RectI>, clear: i32, keeping_room: bool) -> RectI { IslandLayout::island_space(screen, work, clear, keeping_room) }
pub fn frame_rect(monitor: RectI, scale: f32, cfg: &IslandCfg) -> RectI { IslandLayout::frame_rect(monitor, scale, cfg) }
pub fn shoulder_dip(cfg: &IslandCfg, size: SizeClass) -> f32 { IslandLayout::shoulder_dip(cfg, size) }
pub fn corner_radius(cfg: &IslandCfg, size: SizeClass, scale: f32) -> f32 { IslandLayout::corner_radius(cfg, size, scale) }
