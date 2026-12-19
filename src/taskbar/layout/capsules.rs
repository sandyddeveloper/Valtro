//! Style-aware dock metrics and grouped status-capsule bounds.

use crate::layout::RectF;

use super::DockParts;

/// Layout spacing metrics supplied by the active [`crate::config::BarStyle`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutMetrics {
    pub pad: f32,
    pub status_gap: f32,
    pub button: f32,
}

impl LayoutMetrics {
    /// Default compact metrics matching original pixel layout tests.
    pub const DEFAULT: Self = Self {
        pad: super::DOCK_PAD,
        status_gap: 0.0,
        button: super::BUTTON_W,
    };
}

impl DockParts {
    /// Returns the union bounding rectangle of all non-clock status controls on the dock.
    pub fn status_rect(&self, vertical: bool) -> Option<RectF> {
        let mut iter = self
            .chevron
            .into_iter()
            .chain(self.tray.iter().copied())
            .chain(self.mic)
            .chain(self.lang)
            .chain(self.net)
            .chain(self.sound)
            .chain(self.quick)
            .chain(self.battery);
        let first = iter.next()?;
        let bounds = iter.fold(first, |acc, r| {
            let x0 = acc.x.min(r.x);
            let y0 = acc.y.min(r.y);
            let x1 = (acc.x + acc.w).max(r.x + r.w);
            let y1 = (acc.y + acc.h).max(r.y + r.h);
            RectF { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
        });
        let _ = vertical;
        Some(bounds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskbar::layout::{Contents, layout_dock_with};

    #[test]
    fn status_rect_spans_visible_system_controls_excluding_clock() {
        let m = LayoutMetrics { pad: 10.0, status_gap: 6.0, button: 40.0 };
        let c = Contents { tasks: 2, net: true, sound: true, battery: true, clock: true, ..Contents::default() };
        let parts = layout_dock_with(52.0, 900.0, false, c, m);
        let sr = parts.status_rect(false).expect("status capsule rect");
        let clk = parts.clock.expect("clock rect");
        assert!(sr.x >= parts.net.unwrap().x - 0.01);
        assert!((sr.x + sr.w - (parts.battery.unwrap().x + parts.battery.unwrap().w)).abs() < 0.01);
        assert!(sr.x + sr.w + 5.9 < clk.x, "gap keeps status and clock capsules separated");
    }
}
