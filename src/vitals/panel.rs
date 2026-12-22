//! Standalone `Panel` implementation for the System Vitals screen (`PanelId::Vitals`).

use crate::events::AppEvent;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId, VitalsHud, WheelSummary};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::Painter;

use super::actions::{VitalsState, handle_action, sync_state};
use super::card::draw_vitals;
use super::sampler::VitalsSampler;

/// Standalone Dynamic Island tab showing FPS + graph, System & RAM Heat, and Fan/Cooldown.
#[derive(Default)]
pub struct VitalsPanel {
    pub(super) state: VitalsState,
    sampler: VitalsSampler,
    panel_open: bool,
}

impl VitalsPanel {
    pub fn new() -> Self {
        Self::default()
    }

    fn sync(&mut self, cfg: &crate::config::Config, tx: &crate::events::EventSender, apply_mode: bool) {
        sync_state(&mut self.state, &mut self.sampler, self.panel_open, cfg, tx, apply_mode);
    }
}

impl Panel for VitalsPanel {
    fn id(&self) -> PanelId {
        PanelId::Vitals
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        self.panel_open = true;
        self.sync(ctx.cfg, ctx.tx, false);
    }

    fn on_close(&mut self, ctx: &mut Ctx) {
        self.panel_open = false;
        self.sync(ctx.cfg, ctx.tx, false);
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        draw_vitals(p, area, &self.state, hits);
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Vitals(va) = a else { return false };
        handle_action(va, &mut self.state, &mut self.sampler, self.panel_open, ctx.cfg, ctx.tx)
    }

    fn on_event(&mut self, e: &AppEvent, ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::VitalsSample(s) => {
                let cooling_changed = self.state.cooling != s.cooling;
                self.state.record(s.clone());
                if cooling_changed {
                    self.sync(ctx.cfg, ctx.tx, false);
                }
                self.panel_open || self.state.closed_hud || self.state.cooling
            }
            AppEvent::ConfigChanged => {
                self.sync(ctx.cfg, ctx.tx, true);
                false
            }
            _ => false,
        }
    }

    fn vitals_hud(&self) -> Option<VitalsHud> {
        if !self.state.closed_hud && !self.state.cooling {
            return None;
        }
        let s = self.state.sample.as_ref()?;
        Some(VitalsHud {
            fps: s.fps.round() as u32,
            temp_c: s.system_temp_c.or(s.gpu_temp_c),
            cooling: s.cooling,
            target_c: s.cooldown_target_c,
            fan_rpm: s.fan_rpm,
        })
    }

    fn wheel_summary(&self) -> Option<WheelSummary> {
        let s = self.state.sample.as_ref()?;
        let t = s.system_temp_c.or(s.gpu_temp_c);
        let mem = super::card::mem_pct(s.ram_used, s.ram_total).round() as u32;
        let detail = t.map_or_else(|| format!("RAM {mem}%"), |c| format!("{c:.0}°C · RAM {mem}%"));
        let accent = if s.cooling { crate::config::Rgba(0x38, 0xBD, 0xF8, 0xFF) } else { super::card::heat_color(t) };
        Some(WheelSummary { value: format!("{} FPS", s.fps.round() as u32), detail, accent })
    }
}
