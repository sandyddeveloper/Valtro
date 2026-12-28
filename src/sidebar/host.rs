//! Stateful host for Sidebar's centered Half-Circle Wheel & connected node modals.

use windows::Win32::Foundation::{HWND, LPARAM, POINT};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use super::wheel::{WheelCmd, WheelFrame, WheelHit, draw_wheel, hit_at, lens_target_at};
use super::window::{TIMER_ANIM, TIMER_EXT_CLICK, TIMER_SNOW};
use super::{desired_ids, make_panel};
use crate::config::{Config, Rgba};
use crate::events::EventSender;
use crate::layout::{RectF, RectI};
use crate::monitors::MonitorInfo;
use crate::panels::{Ctx, Panel, PanelId};
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::render::snow::{SnowSpec, WinterSnow};
use crate::taskbar::lens::{FRAME_MS as LENS_MS, Lens};
use crate::ui::hit::Action;
use crate::ui::hover::{Hover, animations_on};
use crate::ui::painter::{TextCache, draw_on};

const SNOW_MS: u32 = 50;
const EXT_CLICK_MS: u32 = 20;
const ANIM_STEP: f32 = 0.16;
const MODAL_LEAVE_GRACE_MS: u64 = 140;
const HOVER_ALPHA: u8 = 0x1A;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AnimPhase {
    Idle,
    Opening,
    Closing,
}

pub(super) struct SidebarHost {
    pub hwnd: HWND,
    pub visual: IslandVisual,
    pub dev: RenderDevice,
    pub text: TextCache,
    pub tx: EventSender,
    pub cfg: Config,
    pub monitor: MonitorInfo,
    pub pill_rect: RectI,
    pub panels: Vec<Box<dyn Panel>>,
    pub lens: Lens,
    pub anim_timer_on: bool,
    pub ext_watch_on: bool,
    pub anim_phase: AnimPhase,
    pub merged_sent: bool,
    pub hovered_wedge: Option<usize>,
    pub kbd_focus: Option<usize>,
    pub active_modal: Option<usize>,
    pub modal_anim: f32,
    pub modal_leave_at: Option<u64>,
    pub wheel_frame: Option<WheelFrame>,
    pub slider_drag: Option<(PanelId, Action, RectF)>,
    pub hover: Hover,
    pub open: bool,
    pub manual_open: bool,
    pub was_ext_down: bool,
    pub entered_body: bool,
    pub opened_at_ms: u64,
    pub paused: bool,
    pub tracking_leave: bool,
    pub edge_dwell_start: Option<u64>,
    pub leave_at: Option<u64>,
    pub wheel_rect: RectI,
    pub rect: RectI,
    pub drag: Option<((i32, i32), POINT, bool)>,
    pub custom_pos: Option<(f32, f32)>,
    pub snow_acc: f32,
    pub snow_timer_on: bool,
    pub hover_x: Option<f32>,
}

impl SidebarHost {
    pub(super) fn snow_on(&self) -> bool { self.cfg.island.snow && !self.panels.is_empty() }
    pub(super) fn pace(&self) -> f32 { self.cfg.taskbar.speed.pace() }

    fn snow_spec(&self) -> SnowSpec {
        let i = &self.cfg.island;
        SnowSpec {
            cap_h: 5.5, corner_r: 16.0, frost_corners: true,
            density: i.snow_density, effect: i.effect, wind: i.snow_wind,
            hover_x: self.hover_x, accumulation: self.snow_acc, outer_cap: false, flat_top: false,
        }
    }

    pub(super) fn sync(&mut self, cfg: &Config, monitor: MonitorInfo) {
        let cur_id = self.active_modal.and_then(|i| self.panels.get(i)).map(|p| p.id());
        (self.cfg, self.monitor) = (cfg.clone(), monitor);
        let ids = desired_ids(cfg);
        let prev: Vec<PanelId> = self.panels.iter().map(|p| p.id()).collect();
        if ids != prev {
            let mut old = std::mem::take(&mut self.panels);
            self.panels = ids.into_iter().map(|id| match old.iter().position(|p| p.id() == id) {
                Some(i) => old.swap_remove(i),
                None => make_panel(id),
            }).collect();
            self.active_modal = cur_id.and_then(|id| self.panels.iter().position(|p| p.id() == id));
            if self.open {
                let mut ctx = Ctx { cfg: &self.cfg, tx: &self.tx, hwnd: self.hwnd, dev: &self.dev };
                for p in &mut self.panels { p.on_open(&mut ctx); }
            }
        }
        self.visual.set_pace(cfg.taskbar.speed.pace());
        let _ = self.visual.set_theme(&crate::a11y::effective_theme(cfg.active_theme()));
        if !cfg.sidebar.enabled && self.open {
            self.set_open(false);
        } else if self.open && self.anim_phase == AnimPhase::Idle {
            self.place();
            self.redraw();
            self.sync_timers();
        }
    }

    pub(super) fn sync_timers(&mut self) {
        let want_snow = self.open && self.snow_on();
        if want_snow != self.snow_timer_on {
            self.snow_timer_on = want_snow;
            unsafe { if want_snow { SetTimer(Some(self.hwnd), TIMER_SNOW, SNOW_MS, None); } else { self.snow_acc = 0.65; let _ = KillTimer(Some(self.hwnd), TIMER_SNOW); } }
        }
        let want_anim = self.open && (!self.lens.at_rest() || (self.active_modal.is_some() && (self.modal_anim < 1.0 || self.modal_leave_at.is_some())));
        if want_anim != self.anim_timer_on {
            self.anim_timer_on = want_anim;
            unsafe { if want_anim { SetTimer(Some(self.hwnd), TIMER_ANIM, LENS_MS, None); } else { let _ = KillTimer(Some(self.hwnd), TIMER_ANIM); } }
        }
        let want_ext = self.open && self.cfg.sidebar.click_outside_close;
        if want_ext != self.ext_watch_on {
            self.ext_watch_on = want_ext;
            unsafe { if want_ext { SetTimer(Some(self.hwnd), TIMER_EXT_CLICK, EXT_CLICK_MS, None); } else { let _ = KillTimer(Some(self.hwnd), TIMER_EXT_CLICK); } }
        }
    }

    pub(super) fn effective_theme(&self) -> crate::config::Theme {
        crate::a11y::effective_theme(self.cfg.active_theme())
    }

    pub(super) fn allow_keyboard_focus(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, SetForegroundWindow, SetWindowLongPtrW, WS_EX_NOACTIVATE};
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let next = ex & !(WS_EX_NOACTIVATE.0 as isize);
            if next != ex { SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next); }
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub(super) fn on_key(&mut self, vk: u16) -> bool {
        use super::kbd::{WheelKeyAction, handle_key};
        match handle_key(vk, self.panels.len(), self.kbd_focus.or(self.active_modal)) {
            WheelKeyAction::None => false,
            WheelKeyAction::Escape => {
                if self.active_modal.is_some() {
                    (self.active_modal, self.modal_leave_at) = (None, None);
                    crate::a11y::announce(self.hwnd, crate::i18n::tr("Closed widget panel"));
                    self.redraw();
                } else {
                    self.set_open(false);
                }
                true
            }
            WheelKeyAction::Focus(i) => {
                self.kbd_focus = Some(i);
                self.lens.at = i as f32 * super::wheel::WHEEL_SLOT;
                self.lens.on = true;
                self.open_modal(i);
                if let Some(p) = self.panels.get(i) {
                    let msg = format!("{}, {} of {}", crate::i18n::tr(p.id().title()), i + 1, self.panels.len());
                    crate::a11y::announce(self.hwnd, &msg);
                }
                self.redraw();
                self.sync_timers();
                true
            }
            WheelKeyAction::Toggle(i) => {
                self.kbd_focus = Some(i);
                if self.active_modal == Some(i) { self.active_modal = None; } else { self.open_modal(i); }
                self.redraw();
                self.sync_timers();
                true
            }
        }
    }

    pub(super) fn redraw(&mut self) {
        if !self.open { return; }
        let (theme, s) = (self.effective_theme(), self.monitor.scale.max(1.0));
        let full = RectF { x: 0.0, y: 0.0, w: self.wheel_rect.width() as f32 / s, h: self.wheel_rect.height() as f32 / s };
        let (spec, modal_rad, snow_on) = (self.cfg.taskbar.style.spec(), self.cfg.island.radius_expanded.clamp(14.0, 28.0), self.snow_on());
        let (snow_spec, snow_now) = (self.snow_spec(), if snow_on { WinterSnow::now_ms() } else { 0 });
        let (lens, hov, act_m, kbd, m_anim, panels) = (self.lens, self.hovered_wedge, self.active_modal, self.kbd_focus, self.modal_anim, &mut self.panels);
        let mut frame = None;
        let _ = draw_on(self.visual.content_surface(), &self.dev.dwrite, &self.text, &theme, s, |p| {
            frame = Some(draw_wheel(p, full, &theme, spec, modal_rad, panels, &lens, hov, act_m, kbd, m_anim, snow_on.then_some((snow_spec, snow_now))));
        });
        let ctrl_glass = frame.as_ref().map(|f| (RectF { x: f.ctrl_glass.0.x * s, y: f.ctrl_glass.0.y * s, w: f.ctrl_glass.0.w * s, h: f.ctrl_glass.0.h * s }, f.ctrl_glass.1 * s, 1.0));
        let glass_px = frame.as_ref().and_then(|f| f.modal_glass).map(|(r, rad, op)| (RectF { x: r.x * s, y: r.y * s, w: r.w * s, h: r.h * s }, rad * s, op));
        let _ = self.visual.set_ctrl_glass(ctrl_glass);
        let _ = self.visual.set_modal_glass(glass_px);
        self.wheel_frame = frame;
        self.hover.set_area(full);
        self.hover.set_shapes(Vec::new());
        self.apply_hover();
    }

    pub(super) fn apply_hover(&mut self) {
        let hits = self.wheel_frame.as_ref().map_or(&[][..], |f| f.modal_hits.as_slice());
        if !self.hover.sync(hits) { return; }
        let (s, text) = (self.monitor.scale.max(1.0), self.cfg.active_theme().text);
        let lit = self.hover.lit().map(|(r, rad)| (RectF { x: r.x * s, y: r.y * s, w: r.w * s, h: r.h * s }, rad * s));
        let (r, rad) = lit.unzip();
        let _ = self.visual.set_hover(r, rad.unwrap_or(0.0), Rgba(text.0, text.1, text.2, HOVER_ALPHA), animations_on());
    }

    pub(super) fn dip_at(&self, lp: LPARAM) -> (f32, f32) {
        let (s, cx, cy) = (self.monitor.scale.max(1.0), (lp.0 & 0xFFFF) as i16 as i32, (lp.0 >> 16) as i16 as i32);
        ((self.rect.left + cx - self.wheel_rect.left) as f32 / s, (self.rect.top + cy - self.wheel_rect.top) as f32 / s)
    }

    pub(super) fn open_modal(&mut self, idx: usize) {
        if idx >= self.panels.len() { return; }
        if self.active_modal != Some(idx) {
            (self.active_modal, self.modal_anim) = (Some(idx), if animations_on() { 0.10 } else { 1.0 });
            self.panels[idx].on_open(&mut Ctx { cfg: &self.cfg, tx: &self.tx, hwnd: self.hwnd, dev: &self.dev });
        }
        self.modal_leave_at = None;
    }

    pub(super) fn step_anim(&mut self) {
        let mut dirty = false;
        if let Some(next) = self.lens.step(self.pace()) { (self.lens, dirty) = (next, true); }
        if self.active_modal.is_some() && self.modal_anim < 1.0 { (self.modal_anim, dirty) = ((self.modal_anim + ANIM_STEP / self.pace().max(0.4)).min(1.0), true); }
        if let Some(at) = self.modal_leave_at && self.cfg.sidebar.trigger.allows_hover() && unsafe { GetTickCount64() }.saturating_sub(at) >= MODAL_LEAVE_GRACE_MS {
            (self.active_modal, self.modal_leave_at, dirty) = (None, None, true);
        }
        if dirty { self.redraw(); }
        self.sync_timers();
    }

    pub(super) fn hit_kind(&self, x: f32, y: f32) -> WheelHit {
        let s = self.monitor.scale.max(1.0);
        hit_at(x, y, self.wheel_rect.width() as f32 / s, self.wheel_rect.height() as f32 / s, self.panels.len(), &self.lens)
    }

    pub(super) fn in_modal(&self, x: f32, y: f32) -> bool {
        self.wheel_frame.as_ref().is_some_and(|f| f.modal.is_some_and(|m| m.contains(x, y)) || f.bridge.is_some_and(|b| b.contains(x, y)))
    }

    pub(super) fn pointer_on_interactive(&self, x: f32, y: f32) -> bool {
        self.hit_kind(x, y) != WheelHit::None || self.in_modal(x, y)
    }

    pub(super) fn update_pointer(&mut self, x: f32, y: f32) {
        let s = self.monitor.scale.max(1.0);
        let want_lens = lens_target_at(x, y, self.wheel_rect.width() as f32 / s, self.wheel_rect.height() as f32 / s, self.panels.len());
        let next_hov = match self.hit_kind(x, y) { WheelHit::Wedge(i) => Some(i), _ => None };
        let (in_modal, prev_modal, prev_hov) = (self.in_modal(x, y), self.active_modal, self.hovered_wedge);
        self.hovered_wedge = next_hov;
        let mut dirty = next_hov != prev_hov;
        if let Some(at) = want_lens {
            if !self.lens.on || (self.lens.at - at).abs() > 0.5 { (self.lens.at, self.lens.on, dirty) = (at, true, true); }
        } else if self.lens.on {
            (self.lens.on, dirty) = (false, true);
        }
        if self.cfg.sidebar.trigger.allows_hover() {
            if let Some(w) = next_hov { self.open_modal(w); }
            else if in_modal { self.modal_leave_at = None; }
            else if self.active_modal.is_some() && self.modal_leave_at.is_none() { self.modal_leave_at = Some(unsafe { GetTickCount64() }); }
            dirty |= self.active_modal != prev_modal;
        }
        if dirty { self.redraw(); }
        self.sync_timers();
    }

    pub(super) fn on_click(&mut self, lparam: LPARAM) {
        let (x, y) = self.dip_at(lparam);
        if let Some(idx) = self.active_modal && let Some(frame) = &self.wheel_frame
            && frame.modal.is_some_and(|m| m.contains(x, y))
            && let Some(hr) = frame.modal_hits.iter().rev().find(|h| h.rect.contains(x, y))
        {
            let mut ctx = Ctx { cfg: &self.cfg, tx: &self.tx, hwnd: self.hwnd, dev: &self.dev };
            if self.panels[idx].on_action(&hr.action, &mut ctx) { self.redraw(); }
            return;
        }
        match self.hit_kind(x, y) {
            WheelHit::Cmd(WheelCmd::Settings) => crate::settings::window::open(&self.dev),
            WheelHit::Cmd(WheelCmd::Close) => self.set_open(false),
            WheelHit::Wedge(i) if self.cfg.sidebar.trigger.allows_click() => {
                if self.active_modal == Some(i) { self.active_modal = None; } else { self.open_modal(i); }
                self.redraw();
                self.sync_timers();
            }
            WheelHit::None if self.cfg.sidebar.click_outside_close => self.set_open(false),
            _ => {}
        }
    }
}
