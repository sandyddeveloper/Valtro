//! Pure island presence state machine and hover dwell tracking.

/// Visibility state of the island relative to foreground windows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Presence {
    Hidden,
    FullscreenClock,
    Slim,
    Normal,
}

impl Presence {
    /// True while fullscreen suppression blocks popups, hover-expand, and volume keys.
    pub fn blocks_island(self) -> bool {
        matches!(self, Presence::Hidden | Presence::FullscreenClock)
    }
}

/// Decision produced by the island toggle shortcut.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToggleDecision {
    Expand,
    Collapse,
    Ignore,
}

/// Tracks pointer dwell duration before opening the island on hover.
#[derive(Default)]
pub struct HoverDwell {
    since: Option<u64>,
    fired: bool,
    blocked: bool,
}

impl HoverDwell {
    /// Feeds pointer containment at `now_ms`; returns true once after `delay_ms` has elapsed.
    pub fn update(&mut self, inside: bool, now_ms: u64, delay_ms: u32) -> bool {
        if !inside {
            *self = Self::default();
            return false;
        }
        if self.blocked {
            return false;
        }
        let since = *self.since.get_or_insert(now_ms);
        if !self.fired && now_ms - since >= delay_ms as u64 {
            self.fired = true;
            return true;
        }
        false
    }

    /// Prevents immediate re-opening until the pointer leaves the island zone.
    pub fn block_until_leave(&mut self) {
        self.blocked = true;
    }
}
