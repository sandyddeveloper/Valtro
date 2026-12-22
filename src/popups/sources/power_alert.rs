//! Battery threshold alert watcher (`80%` / `100%` while plugged in).

use crate::config::ChargeAlert;

/// Stateful threshold detector with unplug / hysteresis re-arming.
#[derive(Debug)]
pub struct ChargeAlertWatch {
    armed_80: bool,
    armed_100: bool,
    last_cfg: ChargeAlert,
}

impl Default for ChargeAlertWatch {
    fn default() -> Self {
        Self { armed_80: true, armed_100: true, last_cfg: ChargeAlert::Off }
    }
}

impl ChargeAlertWatch {
    /// Evaluates `(battery_pct, ac_plugged)` and returns `Some(80 | 100)` once per crossing.
    pub fn check(&mut self, cfg: ChargeAlert, sample: Option<(u8, bool)>) -> Option<u8> {
        if cfg != self.last_cfg {
            self.last_cfg = cfg;
            self.armed_80 = true;
            self.armed_100 = true;
        }
        if cfg == ChargeAlert::Off {
            return None;
        }
        let Some((pct, plugged)) = sample else { return None };
        if !plugged {
            self.armed_80 = true;
            self.armed_100 = true;
            return None;
        }
        if pct < 77 {
            self.armed_80 = true;
        }
        if pct < 97 {
            self.armed_100 = true;
        }
        if cfg.wants_100() && pct >= 100 && self.armed_100 {
            self.armed_100 = false;
            self.armed_80 = false;
            return Some(100);
        }
        if cfg.wants_80() && pct >= 80 && self.armed_80 && pct < 100 {
            self.armed_80 = false;
            return Some(80);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charge_alert_fires_once_per_threshold_and_rearms_on_unplug_or_drop() {
        let mut w = ChargeAlertWatch::default();
        assert_eq!(w.check(ChargeAlert::Both, None), None);
        assert_eq!(w.check(ChargeAlert::Both, Some((82, false))), None);
        assert_eq!(w.check(ChargeAlert::Both, Some((79, true))), None);
        assert_eq!(w.check(ChargeAlert::Both, Some((80, true))), Some(80));
        assert_eq!(w.check(ChargeAlert::Both, Some((84, true))), None);
        assert_eq!(w.check(ChargeAlert::Both, Some((100, true))), Some(100));
        assert_eq!(w.check(ChargeAlert::Both, Some((100, true))), None);
        assert_eq!(w.check(ChargeAlert::Both, Some((95, false))), None);
        assert_eq!(w.check(ChargeAlert::At80, Some((80, true))), Some(80));
        assert_eq!(w.check(ChargeAlert::At80, Some((100, true))), None);
    }
}
