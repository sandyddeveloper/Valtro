//! Action types, dispatching, and sampler synchronization for `VitalsPanel`.

use crate::events::{AppEvent, EventSender};
use crate::vitals::sampler::{VitalsSampler, cfg_fan_mode};
use crate::vitals::{FanMode, Ring, VitalsSample};

/// Interactive actions emitted inside the System Vitals screen and closed-pill cooling badge.
#[derive(Clone, Debug, PartialEq)]
pub enum VitalsAction {
    SetFanAuto,
    SetFanManual(u8),
    FanSlider,
    SlideFan(f32, bool),
    ToggleCooldown,
    TogglePowerCooldown,
    ResolveSensors,
}

/// Stateful view + rolling 60-sample graph history for the System Vitals screen.
#[derive(Default)]
pub struct VitalsState {
    pub sample: Option<VitalsSample>,
    pub closed_hud: bool,
    pub power_cooldown: bool,
    pub cooldown_target_c: u32,
    pub fan_mode: FanMode,
    pub cooling: bool,
    pub(super) fps_hist: Ring,
    pub(super) sys_hist: Ring,
    pub(super) ram_hist: Ring,
    pub(super) fan_hist: Ring,
}

impl VitalsState {
    pub fn record(&mut self, s: VitalsSample) {
        self.fps_hist.push(s.fps);
        self.sys_hist.push(s.system_temp_c.unwrap_or(0.0));
        self.ram_hist.push(s.ram_temp_c.unwrap_or_else(|| super::card::mem_pct(s.ram_used, s.ram_total)));
        let fan_val = s.fan_pct.map(f32::from).or_else(|| s.fan_rpm.map(|r| (r as f32 / 60.0).min(100.0))).unwrap_or(0.0);
        self.fan_hist.push(fan_val);
        self.cooling = s.cooling;
        self.sample = Some(s);
    }

    pub fn needs_sampler(&self, panel_open: bool) -> bool {
        panel_open || self.closed_hud || self.cooling
    }
}

/// Handles System Vitals actions and synchronizes the lazy background sampler.
pub fn handle_action(
    a: &VitalsAction,
    vitals: &mut VitalsState,
    sampler: &mut VitalsSampler,
    open: bool,
    cfg: &crate::config::Config,
    tx: &EventSender,
) -> bool {
    match a {
        VitalsAction::SetFanAuto => {
            vitals.fan_mode = FanMode::Auto;
            sampler.set_fan_mode(FanMode::Auto);
            let _ = crate::settings::edit::save_key("vitals", "fan_mode", "\"auto\"");
        }
        VitalsAction::SetFanManual(pct) => {
            let c = (*pct).clamp(30, 100);
            vitals.fan_mode = FanMode::Manual(c);
            sampler.set_fan_mode(FanMode::Manual(c));
            let _ = crate::settings::edit::save_keys("vitals", &[("fan_mode", "\"manual\""), ("manual_fan_pct", &c.to_string())]);
        }
        VitalsAction::FanSlider => {}
        VitalsAction::SlideFan(f, done) => {
            let pct = (30.0 + f.clamp(0.0, 1.0) * 70.0).round() as u8;
            vitals.fan_mode = FanMode::Manual(pct);
            sampler.set_fan_mode(FanMode::Manual(pct));
            if *done {
                let _ = crate::settings::edit::save_keys("vitals", &[("fan_mode", "\"manual\""), ("manual_fan_pct", &pct.to_string())]);
            }
        }
        VitalsAction::ToggleCooldown => {
            vitals.cooling = !vitals.cooling;
            sync_state(vitals, sampler, open, cfg, tx, false);
            sampler.set_cooldown(vitals.cooling);
        }
        VitalsAction::TogglePowerCooldown => {
            let next = !vitals.power_cooldown;
            vitals.power_cooldown = next;
            vitals.cooling = next;
            let _ = crate::settings::edit::save_key("vitals", "power_cooldown", if next { "true" } else { "false" });
            sync_state(vitals, sampler, open, cfg, tx, false);
            if next {
                sampler.set_cooldown(true);
            }
        }
        VitalsAction::ResolveSensors => {
            let _ = super::resolve::launch_helper().inspect_err(|e| crate::log::debug(&format!("resolve sensors: {e}")));
            tx.send(AppEvent::CloseIsland);
        }
    }
    true
}

/// Synchronizes vitals configuration and starts or stops the lazy sampler thread.
pub fn sync_state(
    vitals: &mut VitalsState,
    sampler: &mut VitalsSampler,
    open: bool,
    cfg: &crate::config::Config,
    tx: &EventSender,
    apply_cfg_mode: bool,
) {
    vitals.closed_hud = cfg.vitals.closed_hud;
    vitals.power_cooldown = cfg.vitals.power_cooldown;
    vitals.cooldown_target_c = cfg.vitals.target_c();
    if apply_cfg_mode {
        vitals.fan_mode = cfg_fan_mode(&cfg.vitals);
    }
    sampler.sync_running(vitals.needs_sampler(open), &cfg.vitals, tx);
}
