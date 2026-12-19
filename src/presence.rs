//! Pure island presence state machine, hover dwell tracking, and pointer hit zones.

use crate::config::{Dodge, Idle, IslandCfg, OpenOn};
use crate::layout::{RectI, SizeClass};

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

/// Encapsulates island visibility, rest sizing, and pointer catch-zone policies.
pub struct PresencePolicy;

impl PresencePolicy {
    pub fn evaluate(fullscreen: bool, maximized: bool, cfg: &IslandCfg) -> Presence {
        if fullscreen {
            if cfg.fullscreen_clock {
                return Presence::FullscreenClock;
            }
            if cfg.hide_in_fullscreen {
                return Presence::Hidden;
            }
        }
        if (fullscreen || maximized) && cfg.dodge == Dodge::Slim {
            return Presence::Slim;
        }
        Presence::Normal
    }

    pub fn rest_size(presence: Presence, live: bool, idle: Idle, music_line: bool, music_title: bool) -> SizeClass {
        if presence == Presence::FullscreenClock {
            return SizeClass::Idle;
        }
        match (presence, live, idle) {
            (Presence::Slim, _, _) | (_, false, Idle::Line | Idle::Hidden) => SizeClass::Slim,
            (_, true, _) if music_line => SizeClass::Slim,
            (_, true, _) if music_title => SizeClass::Music,
            (_, false, Idle::Clock) => SizeClass::Idle,
            _ => SizeClass::Collapsed,
        }
    }

    pub fn unseen(size: SizeClass, live: bool, idle: Idle) -> bool {
        size == SizeClass::Slim && !live && idle == Idle::Hidden
    }

    pub fn opens_on_hover(open_on: OpenOn) -> bool {
        open_on == OpenOn::Hover
    }

    pub fn closed_click_through(open_on: OpenOn, has_popup: bool, idle_hidden: bool) -> bool {
        idle_hidden || (!has_popup && Self::opens_on_hover(open_on))
    }

    pub fn toggle_action(is_open: bool, paused: bool) -> ToggleDecision {
        if paused {
            ToggleDecision::Ignore
        } else if is_open {
            ToggleDecision::Collapse
        } else {
            ToggleDecision::Expand
        }
    }

    pub fn hover_zone(window: RectI, monitor_top: i32) -> RectI {
        RectI { top: monitor_top.min(window.top), ..window }
    }

    pub fn catch_zone(island: RectI, area_top: i32, monitor_top: i32, clear: i32, catch: i32) -> RectI {
        if area_top <= monitor_top {
            return island;
        }
        RectI { top: area_top - clear, bottom: island.bottom.max(area_top + catch), ..island }
    }
}

pub fn presence(fullscreen: bool, maximized: bool, cfg: &IslandCfg) -> Presence { PresencePolicy::evaluate(fullscreen, maximized, cfg) }
pub fn rest_size(p: Presence, live: bool, idle: Idle, music_line: bool, music_title: bool) -> SizeClass {
    PresencePolicy::rest_size(p, live, idle, music_line, music_title)
}
pub fn unseen(size: SizeClass, live: bool, idle: Idle) -> bool { PresencePolicy::unseen(size, live, idle) }
pub fn opens_on_hover(open_on: OpenOn) -> bool { PresencePolicy::opens_on_hover(open_on) }
pub fn closed_click_through(open_on: OpenOn, has_popup: bool, idle_hidden: bool) -> bool {
    PresencePolicy::closed_click_through(open_on, has_popup, idle_hidden)
}
pub fn toggle_action(is_open: bool, paused: bool) -> ToggleDecision { PresencePolicy::toggle_action(is_open, paused) }
pub fn hover_zone(window: RectI, monitor_top: i32) -> RectI { PresencePolicy::hover_zone(window, monitor_top) }
pub fn catch_zone(island: RectI, area_top: i32, monitor_top: i32, clear: i32, catch: i32) -> RectI {
    PresencePolicy::catch_zone(island, area_top, monitor_top, clear, catch)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(hide: bool, dodge: Dodge) -> IslandCfg {
        IslandCfg { hide_in_fullscreen: hide, dodge, ..IslandCfg::default() }
    }

    #[test]
    fn below_a_bar_the_closed_island_catches_the_pointer_in_a_taller_strip() {
        let line = RectI { left: 900, top: 53, right: 1020, bottom: 57 };
        assert_eq!(catch_zone(line, 0, 0, 5, 35), line);
        assert_eq!(catch_zone(line, 53, 0, 5, 35), RectI { top: 48, bottom: 88, ..line });
        let tall = RectI { bottom: 120, ..line };
        assert_eq!(catch_zone(tall, 53, 0, 5, 35), RectI { top: 48, ..tall });
    }

    #[test]
    fn fullscreen_hides_or_keeps_clock_when_configured() {
        assert_eq!(presence(true, false, &cfg(true, Dodge::Slim)), Presence::Hidden);
        let c = IslandCfg { hide_in_fullscreen: true, fullscreen_clock: true, dodge: Dodge::Slim, ..IslandCfg::default() };
        assert_eq!(presence(true, false, &c), Presence::FullscreenClock);
        assert_eq!(rest_size(Presence::FullscreenClock, true, Idle::Hidden, true, true), SizeClass::Idle);
        assert!(Presence::FullscreenClock.blocks_island() && Presence::Hidden.blocks_island());
        assert!(!Presence::Slim.blocks_island() && !Presence::Normal.blocks_island());
        assert_eq!(presence(true, false, &cfg(false, Dodge::Slim)), Presence::Slim);
        assert_eq!(presence(true, false, &cfg(false, Dodge::Off)), Presence::Normal);
    }

    #[test]
    fn idle_and_music_rest_sizes_follow_policy() {
        assert_eq!(rest_size(Presence::Normal, false, Idle::Clock, false, false), SizeClass::Idle);
        assert_eq!(rest_size(Presence::Normal, false, Idle::Line, false, false), SizeClass::Slim);
        assert_eq!(rest_size(Presence::Normal, false, Idle::Pill, false, false), SizeClass::Collapsed);
        assert_eq!(rest_size(Presence::Normal, true, Idle::Line, false, false), SizeClass::Collapsed);
        assert_eq!(rest_size(Presence::Slim, true, Idle::Clock, false, false), SizeClass::Slim);
        assert_eq!(rest_size(Presence::Normal, true, Idle::Clock, true, false), SizeClass::Slim);
        assert_eq!(rest_size(Presence::Normal, true, Idle::Clock, false, true), SizeClass::Music);
        assert_eq!(rest_size(Presence::Normal, true, Idle::Clock, true, true), SizeClass::Slim);
    }

    #[test]
    fn hidden_leaves_nothing_drawn_when_idle() {
        assert!(unseen(rest_size(Presence::Normal, false, Idle::Hidden, false, false), false, Idle::Hidden));
        assert!(!unseen(rest_size(Presence::Normal, true, Idle::Hidden, false, false), true, Idle::Hidden));
        assert!(!unseen(SizeClass::Expanded, false, Idle::Hidden));
    }

    #[test]
    fn maximized_click_through_and_toggle_policies() {
        assert_eq!(presence(false, true, &cfg(true, Dodge::Slim)), Presence::Slim);
        assert_eq!(presence(false, true, &cfg(true, Dodge::Off)), Presence::Normal);
        assert!(opens_on_hover(OpenOn::Hover) && !opens_on_hover(OpenOn::Click));
        assert!(closed_click_through(OpenOn::Hover, false, false));
        assert!(!closed_click_through(OpenOn::Hover, true, false));
        assert!(!closed_click_through(OpenOn::Click, false, false));
        assert!(closed_click_through(OpenOn::Click, true, true));
        assert_eq!(toggle_action(false, false), ToggleDecision::Expand);
        assert_eq!(toggle_action(true, false), ToggleDecision::Collapse);
        assert_eq!(toggle_action(false, true), ToggleDecision::Ignore);
    }

    #[test]
    fn dwell_fires_once_after_delay_and_respects_leave_block() {
        let mut d = HoverDwell::default();
        assert!(!d.update(true, 1000, 250));
        assert!(!d.update(true, 1200, 250));
        assert!(d.update(true, 1250, 250));
        assert!(!d.update(true, 1400, 250));
        assert!(!d.update(false, 1500, 250));
        assert!(!d.update(true, 1600, 250));
        assert!(d.update(true, 1850, 250));

        let mut blocked = HoverDwell::default();
        blocked.block_until_leave();
        assert!(!blocked.update(true, 0, 0));
        assert!(!blocked.update(true, 1000, 250));
        assert!(!blocked.update(false, 1100, 250));
        assert!(!blocked.update(true, 1200, 250));
        assert!(blocked.update(true, 1450, 250));

        let mut z = HoverDwell::default();
        assert!(z.update(true, 5, 0));
    }

    #[test]
    fn hover_zone_reaches_the_monitor_top() {
        let w = RectI { left: 600, top: 10, right: 1300, bottom: 335 };
        assert_eq!(hover_zone(w, 0), RectI { left: 600, top: 0, right: 1300, bottom: 335 });
    }
}
