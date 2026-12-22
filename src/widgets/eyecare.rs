//! Silent activity-aware `20-20-20` Eye Care & Hydration/Stretch micro-break engine.
//! Reuses `screentime::watch` Windows idle/display execution checks (0 extra threads).

use crate::config::EyeCareCfg;
use crate::i18n::{tr, trf};
use crate::panels::CountdownView;

/// Interactive actions for the Eye Care card & closed-pill break countdown.
#[derive(Clone, Debug, PartialEq)]
pub enum EyeAction {
    StartBreak,
    Snooze5m,
    DismissBreak,
    Reset,
}

/// Snapshot surfaced to the Sidebar / Widgets card and optional closed pill.
#[derive(Clone, Debug, PartialEq)]
pub struct EyeCareView {
    pub enabled: bool,
    pub in_break: bool,
    pub paused_busy: bool,
    pub break_left_s: u32,
    pub break_total_s: u32,
    pub next_eye_s: u32,
    pub next_hydro_s: u32,
}

impl EyeCareView {
    pub fn countdown_view(&self) -> CountdownView {
        let total = self.break_total_s.max(1) as f32;
        let fraction = if self.in_break { (self.break_left_s as f32 / total).clamp(0.0, 1.0) } else { 0.0 };
        CountdownView {
            label: if self.in_break { format!("Look away {}s", self.break_left_s) } else { format!("Eye {}m", (self.next_eye_s + 59) / 60) },
            fraction,
            focus: true,
            is_break: true,
            paused: self.paused_busy,
            shielded: false,
            done: false,
        }
    }
}

/// Pure, clock-injectable tracker for continuous active PC time & micro-break intervals.
#[derive(Default)]
pub struct EyeCareTracker {
    work_ms: u64,
    hydro_ms: u64,
    break_left_ms: u64,
    in_break: bool,
    paused_busy: bool,
    last_step_ms: u64,
}

/// Outcome of a single `step` evaluation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EyeStepOutcome {
    pub eye_break_started: bool,
    pub eye_break_finished: bool,
    pub hydration_due: bool,
    pub changed: bool,
}

impl EyeCareTracker {
    pub fn reset(&mut self) {
        self.work_ms = 0;
        self.break_left_ms = 0;
        self.in_break = false;
    }

    pub fn snooze_5m(&mut self, cfg: &EyeCareCfg) {
        let work_cap = (cfg.work_min.clamp(10, 60) as u64) * 60_000;
        self.in_break = false;
        self.break_left_ms = 0;
        self.work_ms = work_cap.saturating_sub(5 * 60_000);
    }

    pub fn start_break_now(&mut self, cfg: &EyeCareCfg) {
        self.in_break = true;
        self.break_left_ms = (cfg.break_sec.clamp(10, 60) as u64) * 1000;
    }

    /// Evaluates Windows `idle_ms`, `busy` (game/video/call), and current monotonic `now_ms`.
    pub fn step(&mut self, cfg: &EyeCareCfg, now_ms: u64, idle_ms: u32, busy: bool) -> EyeStepOutcome {
        if !cfg.enabled {
            self.last_step_ms = now_ms;
            if self.work_ms != 0 || self.hydro_ms != 0 || self.in_break {
                *self = Self { last_step_ms: now_ms, ..Self::default() };
                return EyeStepOutcome { changed: true, ..Default::default() };
            }
            return EyeStepOutcome::default();
        }
        let dt = if self.last_step_ms == 0 { 0 } else { now_ms.saturating_sub(self.last_step_ms).min(15_000) };
        self.last_step_ms = now_ms;
        let mut out = EyeStepOutcome::default();
        let break_ms = (cfg.break_sec.clamp(10, 60) as u64) * 1000;
        let work_ms = (cfg.work_min.clamp(10, 60) as u64) * 60_000;
        let hydro_ms = (cfg.hydration_min.min(90) as u64) * 60_000;

        if self.in_break {
            self.break_left_ms = self.break_left_ms.saturating_sub(dt);
            out.changed = true;
            if self.break_left_ms == 0 {
                self.in_break = false;
                self.work_ms = 0;
                out.eye_break_finished = true;
            }
            return out;
        }
        // User naturally looked away or left desk for >= break length -> count as rested.
        if (idle_ms as u64) >= break_ms {
            if self.work_ms > 0 {
                self.work_ms = 0;
                out.changed = true;
            }
            self.paused_busy = false;
            return out;
        }
        let paused = cfg.pause_busy && busy;
        if paused != self.paused_busy {
            self.paused_busy = paused;
            out.changed = true;
        }
        if paused {
            return out;
        }
        self.work_ms = self.work_ms.saturating_add(dt);
        if hydro_ms > 0 {
            self.hydro_ms = self.hydro_ms.saturating_add(dt);
            if self.hydro_ms >= hydro_ms {
                self.hydro_ms = 0;
                out.hydration_due = true;
                out.changed = true;
            }
        }
        if self.work_ms >= work_ms {
            self.in_break = true;
            self.break_left_ms = break_ms;
            out.eye_break_started = true;
            out.changed = true;
        }
        out
    }

    pub fn view(&self, cfg: &EyeCareCfg) -> EyeCareView {
        let work_cap = (cfg.work_min.clamp(10, 60) as u64) * 60_000;
        let hydro_cap = (cfg.hydration_min.min(90) as u64) * 60_000;
        EyeCareView {
            enabled: cfg.enabled,
            in_break: self.in_break,
            paused_busy: self.paused_busy,
            break_left_s: ((self.break_left_ms + 999) / 1000) as u32,
            break_total_s: cfg.break_sec.clamp(10, 60),
            next_eye_s: (work_cap.saturating_sub(self.work_ms) / 1000) as u32,
            next_hydro_s: if hydro_cap == 0 { 0 } else { (hydro_cap.saturating_sub(self.hydro_ms) / 1000) as u32 },
        }
    }
}

pub fn hydration_popup() -> crate::popups::PopupKind {
    crate::popups::PopupKind::Note {
        glyph: '\u{EC32}',
        title: tr("Hydration & Stretch").into(),
        detail: tr("Sip some water and roll your shoulders").into(),
    }
}

pub fn eye_break_popup(sec: u32) -> crate::popups::PopupKind {
    crate::popups::PopupKind::Note {
        glyph: '\u{F78B}',
        title: tr("20-20-20 Eye Break").into(),
        detail: trf("Look 20 ft away for {} seconds", &[&sec]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eyecare_tracks_active_work_pauses_in_games_and_resets_when_away() {
        let cfg = EyeCareCfg { enabled: true, work_min: 10, break_sec: 20, hydration_min: 15, pause_busy: true };
        let mut t = EyeCareTracker::default();
        t.step(&cfg, 1_000, 0, false);
        t.step(&cfg, 16_000, 0, true);
        assert!(t.paused_busy && !t.in_break);
        assert_eq!(t.work_ms, 0);
        // Simulate 40 * 15s = 10 min active work.
        let mut now = 16_000;
        let mut started = false;
        for _ in 0..40 {
            now += 15_000;
            started |= t.step(&cfg, now, 0, false).eye_break_started;
        }
        assert!(started && t.in_break);
        let done = t.step(&cfg, now + 15_000, 0, false);
        assert!(!done.eye_break_finished);
        assert!(t.step(&cfg, now + 21_000, 0, false).eye_break_finished);
        assert!(!t.in_break && t.work_ms == 0);
        // Idle resets accumulated work time naturally.
        t.step(&cfg, now + 36_000, 0, false);
        assert!(t.work_ms > 0);
        t.step(&cfg, now + 41_000, 25_000, false);
        assert_eq!(t.work_ms, 0);
    }
}
