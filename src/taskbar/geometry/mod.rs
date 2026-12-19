//! Pure geometry for the taskbar: where bars and flyouts go.

#[cfg(test)]
mod tests;

use crate::config::{BarEdge, BarMonitors};
use crate::layout::RectI;
use crate::monitors::MonitorInfo;

/// The screen edge a bar is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Bottom,
    Top,
    Left,
    Right,
}

impl Side {
    /// A left or right bar runs top to bottom.
    pub fn is_vertical(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
}

/// Windows' `ABE_*` edge numbers.
pub fn side_from_abe(edge: u32) -> Option<Side> {
    match edge {
        0 => Some(Side::Left),
        1 => Some(Side::Top),
        2 => Some(Side::Right),
        3 => Some(Side::Bottom),
        _ => None,
    }
}

/// The side to use: `Auto` follows Windows' own taskbar, else the bottom.
pub fn resolve_side(edge: BarEdge, windows: Option<Side>) -> Side {
    match edge {
        BarEdge::Auto => windows.unwrap_or(Side::Bottom),
        BarEdge::Bottom => Side::Bottom,
        BarEdge::Top => Side::Top,
        BarEdge::Left => Side::Left,
        BarEdge::Right => Side::Right,
    }
}

/// The bar's rectangle: a strip `thickness_dip` thick along one edge.
pub fn bar_rect(monitor: RectI, scale: f32, thickness_dip: f32, side: Side) -> RectI {
    let t = (thickness_dip * scale).round() as i32;
    match side {
        Side::Bottom => RectI { top: monitor.bottom - t, ..monitor },
        Side::Top => RectI { bottom: monitor.top + t, ..monitor },
        Side::Left => RectI { right: monitor.left + t, ..monitor },
        Side::Right => RectI { left: monitor.right - t, ..monitor },
    }
}

/// The strip a dock reserves along its edge: its thickness plus its gap on
/// both sides, so maximized windows stop beside the dock.
pub fn reserve_rect(monitor: RectI, scale: f32, thick_dip: f32, gap_dip: f32, side: Side) -> RectI {
    bar_rect(monitor, scale, thick_dip + 2.0 * gap_dip, side)
}

/// The dock window: `gap_dip` in from the screen-edge side of `area`,
/// centred along it, and never longer than it. Down a side with `top` it
/// sits at the top instead, `gap_dip` below it, so growing apps extend it
/// downwards and no gap opens above.
pub fn dock_rect(area: RectI, scale: f32, thick_dip: f32, gap_dip: f32, len_dip: f32, side: Side, top: bool) -> RectI {
    let px = |d: f32| (d * scale).round() as i32;
    let (t, g) = (px(thick_dip), px(gap_dip));
    let span = if side.is_vertical() { area.bottom - area.top } else { area.right - area.left };
    let len = px(len_dip).min(span);
    let a = if side.is_vertical() && top {
        area.top + g
    } else {
        (if side.is_vertical() { area.top } else { area.left }) + (span - len) / 2
    };
    match side {
        Side::Bottom => RectI { left: a, top: area.bottom - g - t, right: a + len, bottom: area.bottom - g },
        Side::Top => RectI { left: a, top: area.top + g, right: a + len, bottom: area.top + g + t },
        Side::Left => RectI { left: area.left + g, top: a, right: area.left + g + t, bottom: a + len },
        Side::Right => RectI { left: area.right - g - t, top: a, right: area.right - g, bottom: a + len },
    }
}

/// Where a menu opened by a click on the dock itself hangs from: the
/// pointer (screen px), stretched across the dock's thickness so the menu
/// opens beside the dock rather than over it.
pub fn pointer_anchor(dock: RectI, x: i32, y: i32, vertical: bool) -> RectI {
    if vertical {
        RectI { top: y, bottom: y + 1, ..dock }
    } else {
        RectI { left: x, right: x + 1, ..dock }
    }
}

/// The monitors that should have a bar. `Primary` falls back to the first
/// monitor when Windows names none.
pub fn wanted_monitors(all: &[MonitorInfo], mode: BarMonitors) -> Vec<MonitorInfo> {
    match mode {
        BarMonitors::All => all.to_vec(),
        BarMonitors::Primary => all.iter().find(|m| m.primary).or(all.first()).cloned().into_iter().collect(),
    }
}

/// Bars to create (monitors without one) and bars to remove (by monitor
/// id, for monitors no longer wanted or unplugged).
pub fn reconcile(existing: &[String], wanted: &[MonitorInfo]) -> (Vec<MonitorInfo>, Vec<String>) {
    let create = wanted.iter().filter(|m| !existing.contains(&m.id)).cloned().collect();
    let remove = existing.iter().filter(|id| !wanted.iter().any(|m| &m.id == *id)).cloned().collect();
    (create, remove)
}

/// A `w`×`h` popup next to `anchor` on a bar at `side`, towards the middle
/// of the screen: above it (right edges aligned) on a bottom bar, below it
/// on a top bar, beside it (bottom edges aligned) on a left or right bar.
/// Kept inside the monitor.
pub fn flyout_rect(anchor: RectI, w: i32, h: i32, monitor: RectI, gap: i32, side: Side) -> RectI {
    let fit_x = |x: i32| x.min(monitor.right - w).max(monitor.left);
    let fit_y = |y: i32| y.min(monitor.bottom - h).max(monitor.top);
    let (left, top) = match side {
        Side::Bottom => (fit_x(anchor.right - w), (anchor.top - gap - h).max(monitor.top)),
        Side::Top => (fit_x(anchor.right - w), fit_y(anchor.bottom + gap)),
        Side::Left => (fit_x(anchor.right + gap), fit_y(anchor.bottom - h)),
        Side::Right => (fit_x(anchor.left - gap - w), fit_y(anchor.bottom - h)),
    };
    RectI { left, top, right: left + w, bottom: top + h }
}

/// A popup that belongs to one button (its label, its previews): next to it
/// as `flyout_rect`, but centred on it along the dock, `gap` from the screen's
/// ends.
pub fn beside(anchor: RectI, w: i32, h: i32, screen: RectI, gap: i32, side: Side) -> RectI {
    let mid = if side.is_vertical() {
        let y = (anchor.top + anchor.bottom + h) / 2;
        RectI { top: y, bottom: y, ..anchor }
    } else {
        let x = (anchor.left + anchor.right + w) / 2;
        RectI { left: x, right: x, ..anchor }
    };
    let inner = RectI { left: screen.left + gap, top: screen.top + gap, right: screen.right - gap, bottom: screen.bottom - gap };
    flyout_rect(mid, w, h, inner, gap, side)
}

/// Where a panel (Windows' Search) goes to stay `gap` px clear of a dock
/// along `side` in `area`: its new top-left, or None when it is clear.
pub fn clear_of(panel: RectI, area: RectI, side: Side, gap: i32) -> Option<(i32, i32)> {
    let across = |a0: i32, a1: i32, b0: i32, b1: i32| a0 < b1 && b0 < a1;
    let (w, h) = (panel.right - panel.left, panel.bottom - panel.top);
    let (x, y) = (panel.left, panel.top);
    let spot = match side {
        Side::Bottom if across(panel.left, panel.right, area.left, area.right) => (x, y.min(area.top - gap - h)),
        Side::Top if across(panel.left, panel.right, area.left, area.right) => (x, y.max(area.bottom + gap)),
        Side::Left if across(panel.top, panel.bottom, area.top, area.bottom) => (x.max(area.right + gap), y),
        Side::Right if across(panel.top, panel.bottom, area.top, area.bottom) => (x.min(area.left - gap - w), y),
        _ => (x, y),
    };
    (spot != (x, y)).then_some(spot)
}
