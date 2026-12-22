//! On-demand lightweight `vitals-sampler` background thread (zero idle footprint when closed).

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::config::VitalsCfg;
use crate::events::{AppEvent, EventSender};
use crate::log;

use super::fan::FanController;
use super::fps::FpsReader;
use super::thermal::ThermalReader;
use super::{FanMode, VitalsSample, laptop_model};

const SAMPLE_MS: u64 = 1000;
const FIRST_MS: u64 = 120;

enum Cmd {
    SetFanMode(FanMode),
    SetCooldown(bool),
    ApplyCfg(FanMode, bool, u32),
    Stop,
}

/// Manages lifecycle of the lazy `vitals-sampler` worker thread.
#[derive(Default)]
pub struct VitalsSampler {
    cmd: Option<Sender<Cmd>>,
    worker: Option<JoinHandle<()>>,
}

impl VitalsSampler {
    /// Ensures the sampler is running if and only if `needed` (UI open, closed HUD on, or Cooldown active).
    pub fn sync_running(&mut self, needed: bool, cfg: &VitalsCfg, tx: &EventSender) {
        if needed {
            let mode = cfg_fan_mode(cfg);
            if let Some(ch) = &self.cmd {
                if ch.send(Cmd::ApplyCfg(mode, cfg.power_cooldown, cfg.target_c())).is_ok() {
                    return;
                }
                self.stop();
            }
            let (cmd, worker) = spawn_worker(tx.clone(), mode, cfg.power_cooldown, cfg.target_c());
            self.cmd = Some(cmd);
            self.worker = worker;
        } else {
            self.stop();
        }
    }

    pub fn stop(&mut self) {
        if let Some(ch) = self.cmd.take() {
            let _ = ch.send(Cmd::Stop);
        }
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }

    pub fn set_fan_mode(&self, mode: FanMode) {
        if let Some(ch) = &self.cmd {
            let _ = ch.send(Cmd::SetFanMode(mode));
        }
    }

    pub fn set_cooldown(&self, active: bool) {
        if let Some(ch) = &self.cmd {
            let _ = ch.send(Cmd::SetCooldown(active));
        }
    }
}

impl Drop for VitalsSampler {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) fn cfg_fan_mode(cfg: &VitalsCfg) -> FanMode {
    if cfg.is_manual() { FanMode::Manual(cfg.clamped_manual_pct()) } else { FanMode::Auto }
}

fn spawn_worker(tx: EventSender, init_mode: FanMode, init_power: bool, init_target: u32) -> (Sender<Cmd>, Option<JoinHandle<()>>) {
    let (cmd, rx) = channel();
    let res = std::thread::Builder::new().name("vitals-sampler".into()).spawn(move || {
        let model_name = laptop_model().to_string();
        let mut fps = FpsReader::open();
        let thermal = ThermalReader::open();
        let mut fan = FanController::open(init_mode, init_power, init_target);
        let mut wait = FIRST_MS;
        loop {
            match rx.recv_timeout(Duration::from_millis(wait)) {
                Ok(Cmd::SetFanMode(m)) => {
                    fan.set_mode(m);
                }
                Ok(Cmd::SetCooldown(on)) => {
                    fan.set_cooldown(on);
                }
                Ok(Cmd::ApplyCfg(m, power, target)) => {
                    fan.power_cooldown = power;
                    fan.target_c = target.clamp(40, 85);
                    if !power && fan.cooling_since.is_some() && !fan.support.is_controllable() {
                        fan.stop_cooldown();
                    }
                    fan.set_mode(m);
                }
                Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let f = fps.sample();
            let t = thermal.sample(fan.uses_lhm());
            let heat = t.system_temp_c.or(t.gpu_temp_c);
            let (fan_rpm, fan_pct) = fan.step(heat);
            let cooling = fan.cooling_since.is_some();
            let power_cooling = cooling && !fan.support.is_controllable() && fan.power_cooldown;
            tx.send(AppEvent::VitalsSample(VitalsSample {
                fps: f.fps,
                fps_avg: f.avg,
                fps_low_1pct: f.low_1pct,
                fps_source: f.source,
                fps_target_app: f.target_app,
                system_temp_c: t.system_temp_c,
                gpu_temp_c: t.gpu_temp_c,
                ram_temp_c: t.ram_temp_c,
                ram_used: t.ram_used,
                ram_total: t.ram_total,
                throttling: t.throttling,
                fan_rpm,
                fan_pct,
                fan_support: fan.support.clone(),
                fan_mode: fan.mode,
                cooling,
                power_cooling,
                cooldown_target_c: fan.target_c,
                model_name: model_name.clone(),
            }));
            wait = SAMPLE_MS;
        }
    });
    match res {
        Ok(h) => (cmd, Some(h)),
        Err(e) => {
            log::debug(&format!("vitals sampler failed: {e}"));
            (cmd, None)
        }
    }
}
