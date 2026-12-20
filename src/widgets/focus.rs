//! Pomodoro / Deep Focus session state machine with Distraction Shield and cycle tracking.

use crate::i18n::tr;

const MINUTE_MS: u64 = 60_000;

/// Active phase of a structured Deep Focus / Pomodoro session.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FocusPhase {
    #[default]
    Idle,
    Work,
    Break,
    PausedWork,
    PausedBreak,
}

/// Focus session state tracking work/break presets, completed cycles, and notification shielding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FocusState {
    pub phase: FocusPhase,
    pub work_min: u32,
    pub break_min: u32,
    pub cycles: u32,
    pub shield: bool,
}

impl Default for FocusState {
    fn default() -> Self {
        Self {
            phase: FocusPhase::Idle,
            work_min: 25,
            break_min: 5,
            cycles: 0,
            shield: true,
        }
    }
}

impl FocusState {
    pub fn is_active(self) -> bool {
        self.phase != FocusPhase::Idle
    }

    pub fn is_break(self) -> bool {
        matches!(self.phase, FocusPhase::Break | FocusPhase::PausedBreak)
    }

    pub fn is_paused(self) -> bool {
        matches!(self.phase, FocusPhase::PausedWork | FocusPhase::PausedBreak)
    }

    /// True while Distraction Shield should silence non-critical toast popups.
    pub fn is_shielded(self) -> bool {
        self.shield && self.phase == FocusPhase::Work
    }

    pub fn start(self, work_min: u32, break_min: u32) -> Self {
        Self {
            phase: FocusPhase::Work,
            work_min: work_min.max(1),
            break_min: break_min.max(1),
            ..self
        }
    }

    pub fn toggle_pause(self) -> Self {
        let phase = match self.phase {
            FocusPhase::Work => FocusPhase::PausedWork,
            FocusPhase::PausedWork => FocusPhase::Work,
            FocusPhase::Break => FocusPhase::PausedBreak,
            FocusPhase::PausedBreak => FocusPhase::Break,
            FocusPhase::Idle => FocusPhase::Idle,
        };
        Self { phase, ..self }
    }

    pub fn stop(self) -> Self {
        Self { phase: FocusPhase::Idle, ..self }
    }

    pub fn toggle_shield(self) -> Self {
        Self { shield: !self.shield, ..self }
    }

    pub fn label(self) -> &'static str {
        if self.is_break() { tr("Break") } else { tr("Focus") }
    }

    /// Transitions phase when the current block ends.
    /// Returns `(next_state, completed_work_ms, next_break_minutes)`.
    pub fn advance_on_end(self) -> (Self, Option<u64>, Option<u32>) {
        match self.phase {
            FocusPhase::Work | FocusPhase::PausedWork => {
                let worked = u64::from(self.work_min) * MINUTE_MS;
                let next = Self {
                    phase: FocusPhase::Break,
                    cycles: self.cycles + 1,
                    ..self
                };
                (next, Some(worked), Some(self.break_min))
            }
            FocusPhase::Break | FocusPhase::PausedBreak | FocusPhase::Idle => {
                (Self { phase: FocusPhase::Idle, ..self }, None, None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_work_transitions_to_break_logs_time_and_controls_shield() {
        let idle = FocusState::default();
        assert!(!idle.is_active() && !idle.is_shielded());

        let work = idle.start(25, 5);
        assert!(work.is_active() && work.is_shielded() && !work.is_break());

        let paused = work.toggle_pause();
        assert!(paused.is_paused() && !paused.is_shielded());
        assert_eq!(paused.toggle_pause().phase, FocusPhase::Work);

        let (brk, logged_ms, next_min) = work.advance_on_end();
        assert_eq!(brk.phase, FocusPhase::Break);
        assert_eq!(brk.cycles, 1);
        assert!(!brk.is_shielded());
        assert_eq!(logged_ms, Some(25 * 60_000));
        assert_eq!(next_min, Some(5));

        let (done, logged2, next2) = brk.advance_on_end();
        assert_eq!(done.phase, FocusPhase::Idle);
        assert_eq!((logged2, next2), (None, None));
    }
}
