//! Pure grid-snap placement, vertical stacking, and persisted layout for multi-card Sticky Paper notes.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::config::data_dir;
use crate::kept;
use crate::layout::RectI;
use crate::monitors::{MonitorInfo, work_area};

pub const MAX_CARDS: usize = 4;
pub const GRID_DIP: f32 = 16.0;
pub const EDGE_SNAP_DIP: f32 = 12.0;
pub const DEFAULT_MARGIN_DIP: f32 = 28.0;
pub const DEFAULT_GAP_DIP: f32 = 12.0;
pub const DEFAULT_TOP_DIP: f32 = 68.0;
pub const MIN_OPACITY: u8 = 45;
pub const MAX_OPACITY: u8 = 100;
pub const DEFAULT_OPACITY: u8 = 92;

fn default_opacity() -> u8 {
    DEFAULT_OPACITY
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StickyPos {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StickyLayout {
    #[serde(default)]
    pub positions: BTreeMap<u64, StickyPos>,
    #[serde(default = "default_opacity")]
    pub opacity: u8,
}

impl Default for StickyLayout {
    fn default() -> Self {
        Self { positions: BTreeMap::new(), opacity: DEFAULT_OPACITY }
    }
}

impl StickyLayout {
    pub fn load() -> Self {
        let mut s = kept::load::<Self>(&data_dir().join("sticky_layout.json"));
        s.opacity = s.opacity.clamp(MIN_OPACITY, MAX_OPACITY);
        s
    }

    pub fn save(&self) {
        let _ = kept::save(&data_dir().join("sticky_layout.json"), self);
    }

    pub fn clamped_opacity(&self) -> u8 {
        self.opacity.clamp(MIN_OPACITY, MAX_OPACITY)
    }

    pub fn set_opacity(&mut self, value: u8) {
        self.opacity = value.clamp(MIN_OPACITY, MAX_OPACITY);
    }

    pub fn set_pos(&mut self, id: u64, x: f32, y: f32) {
        self.positions.insert(id, StickyPos { x, y });
    }

    pub fn prune_missing(&mut self, valid_ids: &[u64]) {
        self.positions.retain(|id, _| valid_ids.contains(id));
    }
}

/// Snaps a DIP coordinate to the nearest `16 DIP` grid step.
pub fn snap_to_grid(val: f32) -> f32 {
    (val / GRID_DIP).round() * GRID_DIP
}

/// Snaps a sticky card position `(raw_x, raw_y)` relative to the work area origin onto
/// the `16 DIP` grid, magnet-snapping to work-area edges within `12 DIP`, clamped inside.
pub fn snap_card_pos(raw_x: f32, raw_y: f32, card_w: f32, card_h: f32, work_w: f32, work_h: f32) -> (f32, f32) {
    let max_x = (work_w - card_w).max(0.0);
    let max_y = (work_h - card_h).max(0.0);

    let sx = if raw_x.abs() <= EDGE_SNAP_DIP {
        0.0
    } else if (raw_x - max_x).abs() <= EDGE_SNAP_DIP {
        max_x
    } else {
        snap_to_grid(raw_x)
    };

    let sy = if raw_y.abs() <= EDGE_SNAP_DIP {
        0.0
    } else if (raw_y - max_y).abs() <= EDGE_SNAP_DIP {
        max_y
    } else {
        snap_to_grid(raw_y)
    };

    (sx.clamp(0.0, max_x), sy.clamp(0.0, max_y))
}

/// Default right-edge vertical cascade position (in DIPs relative to work-area origin).
pub fn default_stack_pos(index: usize, heights_dip: &[f32], card_w: f32, work_w: f32, work_h: f32) -> (f32, f32) {
    let x = (work_w - card_w - DEFAULT_MARGIN_DIP).max(0.0);
    let cur_h = heights_dip.get(index).copied().unwrap_or(140.0);
    let mut y = DEFAULT_TOP_DIP;
    for h in heights_dip.iter().take(index) {
        y += h + DEFAULT_GAP_DIP;
    }
    let max_y = (work_h - cur_h - 12.0).max(0.0);
    (x, y.clamp(0.0, max_y))
}

/// Converts a work-area-relative DIP placement (saved or stacked default) to physical pixels.
pub fn resolve_card_rect(
    work: RectI,
    scale: f32,
    card_w: f32,
    card_h: f32,
    saved: Option<&StickyPos>,
    stack_pos: (f32, f32),
) -> RectI {
    let s = scale.max(1.0);
    let work_w = work.width() as f32 / s;
    let work_h = work.height() as f32 / s;
    let max_x = (work_w - card_w).max(0.0);
    let max_y = (work_h - card_h).max(0.0);
    let (dx, dy) = match saved {
        Some(p) => (p.x.clamp(0.0, max_x), p.y.clamp(0.0, max_y)),
        None => (stack_pos.0.clamp(0.0, max_x), stack_pos.1.clamp(0.0, max_y)),
    };
    let (w_px, h_px) = ((card_w * s).round() as i32, (card_h * s).round() as i32);
    let left = work.left + (dx * s).round() as i32;
    let top = work.top + (dy * s).round() as i32;
    RectI { left, top, right: left + w_px, bottom: top + h_px }
}

/// Resolves monitor work area (excluding taskbar/appbars), falling back to full monitor rect.
pub fn work_rect_for(monitor: &MonitorInfo) -> RectI {
    work_area(monitor.rect).unwrap_or(monitor.rect)
}

pub fn opacity_from_ratio(t: f32) -> u8 {
    let span = (MAX_OPACITY - MIN_OPACITY) as f32;
    (MIN_OPACITY as f32 + t.clamp(0.0, 1.0) * span).round() as u8
}

pub fn opacity_ratio(opacity: u8) -> f32 {
    let clamped = opacity.clamp(MIN_OPACITY, MAX_OPACITY);
    (clamped - MIN_OPACITY) as f32 / (MAX_OPACITY - MIN_OPACITY) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_to_grid_rounds_to_16_dip_steps() {
        assert_eq!(snap_to_grid(0.0), 0.0);
        assert_eq!(snap_to_grid(7.0), 0.0);
        assert_eq!(snap_to_grid(8.0), 16.0);
        assert_eq!(snap_to_grid(39.0), 32.0);
        assert_eq!(snap_to_grid(41.0), 48.0);
    }

    #[test]
    fn snap_card_pos_magnets_to_work_area_edges_and_grid() {
        // Near left/top edges within 12 DIP -> magnet to 0.
        assert_eq!(snap_card_pos(9.0, 11.0, 276.0, 140.0, 1280.0, 720.0), (0.0, 0.0));
        // Near right/bottom edges within 12 DIP -> magnet to max_x/max_y.
        let max_x = 1280.0 - 276.0;
        let max_y = 720.0 - 140.0;
        assert_eq!(snap_card_pos(max_x - 10.0, max_y + 6.0, 276.0, 140.0, 1280.0, 720.0), (max_x, max_y));
        // Interior position snaps cleanly to 16 DIP grid.
        assert_eq!(snap_card_pos(103.0, 201.0, 276.0, 140.0, 1280.0, 720.0), (96.0, 208.0));
    }

    #[test]
    fn snap_card_pos_clamps_inside_work_area() {
        assert_eq!(snap_card_pos(-200.0, -80.0, 276.0, 140.0, 1000.0, 600.0), (0.0, 0.0));
        assert_eq!(snap_card_pos(999.0, 999.0, 276.0, 140.0, 1000.0, 600.0), (724.0, 460.0));
    }

    #[test]
    fn default_stack_cascades_down_right_edge_without_overlap() {
        let hs = [120.0, 150.0, 130.0];
        let p0 = default_stack_pos(0, &hs, 276.0, 1280.0, 800.0);
        let p1 = default_stack_pos(1, &hs, 276.0, 1280.0, 800.0);
        let p2 = default_stack_pos(2, &hs, 276.0, 1280.0, 800.0);
        assert_eq!(p0.0, 1280.0 - 276.0 - DEFAULT_MARGIN_DIP);
        assert_eq!(p0.1, DEFAULT_TOP_DIP);
        assert_eq!(p1.1, p0.1 + 120.0 + DEFAULT_GAP_DIP);
        assert_eq!(p2.1, p1.1 + 150.0 + DEFAULT_GAP_DIP);
    }

    #[test]
    fn opacity_roundtrips_and_clamps_bounds() {
        assert_eq!(opacity_from_ratio(0.0), MIN_OPACITY);
        assert_eq!(opacity_from_ratio(1.0), MAX_OPACITY);
        assert_eq!(opacity_from_ratio(-1.0), MIN_OPACITY);
        assert_eq!(opacity_from_ratio(2.0), MAX_OPACITY);
        for op in [45, 60, 75, 92, 100] {
            assert_eq!(opacity_from_ratio(opacity_ratio(op)), op);
        }
    }

    #[test]
    fn layout_json_roundtrip_preserves_positions_and_opacity() {
        let mut l = StickyLayout::default();
        l.set_opacity(78);
        l.set_pos(42, 160.0, 96.0);
        l.set_pos(99, 640.0, 224.0);
        l.prune_missing(&[42]);
        let json = serde_json::to_string(&l).unwrap();
        let back: StickyLayout = serde_json::from_str(&json).unwrap();
        assert_eq!(back.opacity, 78);
        assert_eq!(back.positions.get(&42), Some(&StickyPos { x: 160.0, y: 96.0 }));
        assert!(!back.positions.contains_key(&99));
    }
}
