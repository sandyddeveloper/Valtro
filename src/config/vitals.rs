//! Configuration schema for `[vitals]` hardware monitoring, closed-pill HUD, and cooldown policy.

use serde::Deserialize;

/// User configuration for System Vitals (FPS, thermals, fan mode, and cooldown behavior).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VitalsCfg {
    /// Show compact live FPS & heat readout on the closed Dynamic Island pill.
    pub closed_hud: bool,
    /// Allow Windows Active cooling + temporary CPU boost cap on laptops without OEM fan control.
    pub power_cooldown: bool,
    /// Target system temperature (°C) where adaptive Cooldown restores Auto mode.
    pub cooldown_target_c: u32,
    /// Preferred fan mode when hardware supports manual control (`"auto"` or `"manual"`).
    pub fan_mode: String,
    /// Manual fan duty percentage (`30..=100`) when `fan_mode = "manual"`.
    pub manual_fan_pct: u8,
}

impl Default for VitalsCfg {
    fn default() -> Self {
        Self {
            closed_hud: false,
            power_cooldown: false,
            cooldown_target_c: 55,
            fan_mode: "auto".into(),
            manual_fan_pct: 80,
        }
    }
}

impl VitalsCfg {
    /// Clamps `cooldown_target_c` to safe laptop operating bounds (`40..=85 °C`).
    pub fn target_c(&self) -> u32 {
        self.cooldown_target_c.clamp(40, 85)
    }

    /// Clamps manual fan target duty to `30..=100%`.
    pub fn clamped_manual_pct(&self) -> u8 {
        self.manual_fan_pct.clamp(30, 100)
    }

    /// True when manual fan control is selected in config.
    pub fn is_manual(&self) -> bool {
        self.fan_mode.eq_ignore_ascii_case("manual")
    }
}
