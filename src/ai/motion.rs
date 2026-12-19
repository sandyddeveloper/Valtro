//! Spring physics, grid slot geometry, and drag-reorder tracking for the AI grid.

use crate::layout::RectF;

pub const COLUMNS: usize = 7;
pub const GAP: f32 = 6.0;
pub const SLOT_INSET: f32 = 2.0;
pub const OVERFLOW_DIP: f32 = 6.0;

pub const OMEGA_SLOT: f32 = 22.0;
pub const OMEGA_FOLLOW: f32 = 55.0;
pub const OMEGA_DROP: f32 = 24.0;
pub const OMEGA_LIFT: f32 = 26.0;
pub const MAX_DT: f32 = 0.05;
pub const REST_POS: f32 = 0.15;
pub const REST_VEL: f32 = 3.0;
pub const REST_LIFT: f32 = 0.005;
pub const REST_LIFT_VEL: f32 = 0.05;

#[derive(Clone, Copy, Debug, Default)]
pub struct Spring {
    pub pos: f32,
    pub vel: f32,
}

impl Spring {
    pub fn at(pos: f32) -> Self {
        Self { pos, vel: 0.0 }
    }

    pub fn snap(&mut self, target: f32) {
        self.pos = target;
        self.vel = 0.0;
    }

    pub fn step(&mut self, target: f32, omega: f32, dt: f32, rest_dist: f32, rest_vel: f32) -> bool {
        let dt = dt.clamp(0.0, MAX_DT);
        let decay = (-omega * dt).exp();
        let from = self.pos - target;
        let carry = (self.vel + omega * from) * dt;
        self.pos = target + (from + carry) * decay;
        self.vel = (self.vel - omega * carry) * decay;
        let moving = (self.pos - target).abs() > rest_dist || self.vel.abs() > rest_vel;
        if !moving {
            self.snap(target);
        }
        moving
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub x: Spring,
    pub y: Spring,
    pub lift: Spring,
}

impl Motion {
    pub fn at(x: f32, y: f32) -> Self {
        Self { x: Spring::at(x), y: Spring::at(y), lift: Spring::at(0.0) }
    }
}

pub struct Drag {
    pub key: String,
    pub index: usize,
    pub before: Vec<String>,
    pub origin: (f32, f32),
    pub grab: (f32, f32),
    pub pointer: (f32, f32),
    pub active: bool,
}

/// Tile number `i` of `n`: up to seven a row, fewer share the width.
pub fn tile(i: usize, n: usize, area: RectF) -> RectF {
    let cols = n.clamp(1, COLUMNS);
    let rows = n.div_ceil(cols).max(1);
    let w = (area.w - GAP * (cols - 1) as f32) / cols as f32;
    let h = (area.h - GAP * (rows - 1) as f32) / rows as f32;
    RectF { x: area.x + (i % cols) as f32 * (w + GAP), y: area.y + (i / cols) as f32 * (h + GAP), w, h }
}

pub fn drag_top_left(pointer: (f32, f32), grab: (f32, f32), size: (f32, f32), area: RectF) -> (f32, f32) {
    let min_x = area.x - OVERFLOW_DIP;
    let max_x = (area.x + area.w - size.0 + OVERFLOW_DIP).max(min_x);
    let min_y = area.y - OVERFLOW_DIP;
    let max_y = (area.y + area.h - size.1 + OVERFLOW_DIP).max(min_y);
    ((pointer.0 - grab.0).clamp(min_x, max_x), (pointer.1 - grab.1).clamp(min_y, max_y))
}

pub fn target_slot(cx: f32, cy: f32, current: usize, count: usize, area: RectF) -> usize {
    if count <= 1 {
        return 0;
    }
    if let Some(idx) = (0..count).find(|&idx| tile(idx, count, area).inset(SLOT_INSET).contains(cx, cy)) {
        return idx;
    }
    let last = tile(count - 1, count, area);
    if cy >= last.y && cx >= last.x + last.w {
        return count - 1;
    }
    if !area.contains(cx, cy) {
        return (0..count)
            .min_by(|&a, &b| {
                let dist = |idx| {
                    let rect = tile(idx, count, area);
                    (rect.x + rect.w / 2.0 - cx).powi(2) + (rect.y + rect.h / 2.0 - cy).powi(2)
                };
                dist(a).total_cmp(&dist(b))
            })
            .unwrap_or(current);
    }
    current
}

pub fn same_area(a: RectF, b: RectF) -> bool {
    (a.x - b.x).abs() < 0.5 && (a.y - b.y).abs() < 0.5 && (a.w - b.w).abs() < 0.5 && (a.h - b.h).abs() < 0.5
}
