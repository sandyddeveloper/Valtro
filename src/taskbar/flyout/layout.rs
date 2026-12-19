//! Pure layout, sizing, and hit-testing geometry for taskbar flyouts and menus.

use super::{
    CLOSE_W, FlyoutKind, GAP, MENU_HEADER_H, MENU_ROW_H, MENU_SEP_H, MENU_W, PAD, REOPEN_MS, ROW_H,
};
use crate::taskbar::geometry::Side;
use crate::layout::{RectF, RectI};

/// Whether a click should open `kind`, given when a flyout last closed.
pub fn should_reopen(last_close: Option<(&FlyoutKind, u64)>, kind: &FlyoutKind, now_ms: u64) -> bool {
    !matches!(last_close, Some((k, t)) if k == kind && now_ms.saturating_sub(t) < REOPEN_MS)
}

/// The rows of a windows list `w` DIP wide.
pub fn row_rects(n: usize, w: f32) -> Vec<RectF> {
    (0..n).map(|i| RectF { x: PAD, y: PAD + i as f32 * ROW_H, w: w - 2.0 * PAD, h: ROW_H }).collect()
}

pub fn list_height(n: usize) -> f32 {
    2.0 * PAD + n as f32 * ROW_H
}

/// Kind of row inside a glass menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuRowKind {
    Item,
    Header,
    Separator,
}

impl MenuRowKind {
    pub fn height(self) -> f32 {
        match self {
            MenuRowKind::Item => MENU_ROW_H,
            MenuRowKind::Header => MENU_HEADER_H,
            MenuRowKind::Separator => MENU_SEP_H,
        }
    }
}

/// The rows of a menu of `n` items.
pub fn menu_rows(n: usize) -> Vec<RectF> {
    (0..n).map(|i| RectF { x: PAD, y: PAD + i as f32 * MENU_ROW_H, w: MENU_W - 2.0 * PAD, h: MENU_ROW_H }).collect()
}

/// A menu's size (DIP).
pub fn menu_size(n: usize) -> (f32, f32) {
    (MENU_W, 2.0 * PAD + n as f32 * MENU_ROW_H)
}

/// Computes row rectangles and total `(width, height)` in DIP for mixed menu rows.
pub fn menu_layout(kinds: &[MenuRowKind], width: f32) -> (Vec<RectF>, (f32, f32)) {
    let mut rects = Vec::with_capacity(kinds.len());
    let mut y = PAD;
    let w = width - 2.0 * PAD;
    for kind in kinds {
        let h = kind.height();
        rects.push(RectF { x: PAD, y, w, h });
        y += h;
    }
    (rects, (width, y + PAD))
}

/// Hit-tests menu rows, ignoring non-interactive headers and separators.
pub fn menu_hit_kinds(rows: &[RectF], kinds: &[MenuRowKind], x: f32, y: f32) -> Option<usize> {
    rows.iter()
        .zip(kinds)
        .position(|(r, k)| *k == MenuRowKind::Item && r.contains(x, y))
}

/// Maximum menu height in DIP between `anchor` and the screen's `monitor` edge
/// along `side`, keeping a `GAP` on both ends.
pub fn menu_max_height(anchor: RectI, monitor: RectI, scale: f32, side: Side) -> f32 {
    let px = match side {
        Side::Bottom => anchor.top - monitor.top,
        Side::Top => monitor.bottom - anchor.bottom,
        Side::Left | Side::Right => monitor.bottom - monitor.top,
    };
    (px as f32 / scale - 2.0 * GAP).max(0.0)
}

/// Trims Jump List `sections` (`(item_count, is_tasks, has_header)`) so the menu fits
/// within `max_h` DIP alongside `fixed_items`. Drops lines from the longest
/// non-Tasks section first, dropping Tasks only when nothing else remains.
pub fn fit_jump_sections(sections: &[(usize, bool, bool)], fixed_items: usize, max_h: f32) -> Vec<usize> {
    let mut keep: Vec<usize> = sections.iter().map(|s| s.0).collect();
    let total_h = |k: &[usize]| -> f32 {
        let mut jump_h = 0.0;
        for (i, &n) in k.iter().enumerate() {
            if n > 0 {
                jump_h += MENU_SEP_H + if sections[i].2 { MENU_HEADER_H } else { 0.0 } + n as f32 * MENU_ROW_H;
            }
        }
        2.0 * PAD + fixed_items as f32 * MENU_ROW_H + jump_h
    };
    while total_h(&keep) > max_h {
        let longest = |tasks: bool| {
            (0..keep.len())
                .filter(|&i| sections[i].1 == tasks && keep[i] > 0)
                .max_by_key(|&i| (keep[i], i))
        };
        let Some(i) = longest(false).or_else(|| longest(true)) else { break };
        keep[i] -= 1;
    }
    keep
}

/// The tray icons kept off the dock: a grid of square cells.
pub const OVERFLOW_COLS: usize = 5;
pub const OVERFLOW_CELL: f32 = 36.0;

/// The cells of `n` icons under "^", row by row.
pub fn overflow_cells(n: usize) -> Vec<RectF> {
    (0..n)
        .map(|i| {
            let (col, row) = ((i % OVERFLOW_COLS) as f32, (i / OVERFLOW_COLS) as f32);
            RectF { x: PAD + col * OVERFLOW_CELL, y: PAD + row * OVERFLOW_CELL, w: OVERFLOW_CELL, h: OVERFLOW_CELL }
        })
        .collect()
}

/// The "^" flyout's size (DIP) for `n` icons.
pub fn overflow_size(n: usize) -> (f32, f32) {
    let cols = n.clamp(1, OVERFLOW_COLS) as f32;
    let rows = n.div_ceil(OVERFLOW_COLS).max(1) as f32;
    (2.0 * PAD + cols * OVERFLOW_CELL, 2.0 * PAD + rows * OVERFLOW_CELL)
}

pub fn menu_hit(rows: &[RectF], x: f32, y: f32) -> Option<usize> {
    rows.iter().position(|r| r.contains(x, y))
}

/// Where a flyout grows from (px, from its corner): the middle of the
/// button that opened it, brought onto the flyout's nearest edge.
pub fn pop_origin(flyout: RectI, anchor: RectI) -> (f32, f32) {
    let cx = (anchor.left + anchor.right) as f32 / 2.0 - flyout.left as f32;
    let cy = (anchor.top + anchor.bottom) as f32 / 2.0 - flyout.top as f32;
    (cx.clamp(0.0, flyout.width() as f32), cy.clamp(0.0, flyout.height() as f32))
}

/// A part of a windows-list row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowHit {
    Open(usize),
    Close(usize),
}

pub fn row_hit(rows: &[RectF], x: f32, y: f32) -> Option<RowHit> {
    let i = rows.iter().position(|r| r.contains(x, y))?;
    let r = rows[i];
    Some(if x >= r.x + r.w - CLOSE_W { RowHit::Close(i) } else { RowHit::Open(i) })
}

/// The part of a row a hover lights up.
pub fn hit_rect(rows: &[RectF], h: RowHit) -> Option<RectF> {
    match h {
        RowHit::Open(i) => rows.get(i).map(|r| RectF { w: r.w - CLOSE_W, ..*r }),
        RowHit::Close(i) => rows.get(i).map(|r| RectF { x: r.x + r.w - CLOSE_W, w: CLOSE_W, ..*r }),
    }
}
