//! Paper-fold & merge animation target math and open/close transitions into the Top Pill.

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, HWND_TOPMOST, KillTimer, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetTimer, SetWindowPos, ShowWindow,
};

use super::host::{AnimPhase, SidebarHost};
use super::wheel::{DEFAULT_H, DEFAULT_W, wheel_center};
use super::window::{TIMER_FOLD_DONE, TIMER_MERGE_PULSE, TIMER_REFRESH, clamp_origin};
use crate::events::AppEvent;
use crate::layout::RectI;
use crate::panels::Ctx;
use crate::taskbar::lens::Lens;
use crate::ui::hover::animations_on;
use crate::window::overlay;

const REFRESH_MS: u32 = 1000;
const FOLD_OUT_MS: i64 = 185;
const UNFOLD_IN_MS: i64 = 165;

/// Screen-space union frame and root transform targets for folding/unfolding into the Pill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoldPlan {
    pub union: RectI,
    pub start_off: Vector2,
    pub end_off: Vector2,
    pub hub_px: Vector2,
    pub pill_scale: Vector2,
}

/// Returns `pill` if valid, otherwise falls back to the top-center Pill footprint on `monitor`.
pub fn effective_pill_rect(pill: RectI, monitor: RectI, scale: f32) -> RectI {
    if pill.width() > 8 && pill.height() > 8 {
        return pill;
    }
    let s = scale.max(1.0);
    let (pw, ph) = ((172.0 * s).round() as i32, (32.0 * s).round() as i32);
    let left = monitor.left + (monitor.width() - pw) / 2;
    let top = monitor.top + (10.0 * s).round() as i32;
    RectI { left, top, right: left + pw, bottom: top + ph }
}

/// Computes pixel transforms so `wheel`'s hub creases & lands dead-center inside `pill`.
pub fn compute_fold_plan(wheel: RectI, pill: RectI, hub_dip: (f32, f32), scale: f32) -> FoldPlan {
    let s = scale.max(1.0);
    let pad = (16.0 * s).round() as i32;
    let union = RectI {
        left: wheel.left.min(pill.left - pad),
        top: wheel.top.min(pill.top - pad),
        right: wheel.right.max(pill.right + pad),
        bottom: wheel.bottom.max(pill.bottom + pad),
    };
    let hub_px = Vector2 { x: hub_dip.0 * s, y: hub_dip.1 * s };
    let start_off = Vector2 { x: (wheel.left - union.left) as f32, y: (wheel.top - union.top) as f32 };
    let pill_cx = (pill.left + pill.right) as f32 * 0.5;
    let pill_cy = (pill.top + pill.bottom) as f32 * 0.5;
    let end_off = Vector2 { x: pill_cx - union.left as f32 - hub_px.x, y: pill_cy - union.top as f32 - hub_px.y };
    let pill_scale = Vector2 {
        x: (pill.width() as f32 / wheel.width().max(1) as f32).clamp(0.10, 0.28),
        y: (pill.height() as f32 / wheel.height().max(1) as f32).clamp(0.03, 0.09),
    };
    FoldPlan { union, start_off, end_off, hub_px, pill_scale }
}

impl SidebarHost {
    pub(super) fn wheel_rect_for(&self) -> RectI {
        let (s, m) = (self.monitor.scale.max(1.0), self.monitor.rect);
        let (w_dip, h_dip) = (DEFAULT_W.min((m.width() as f32 / s - 24.0).max(560.0)), DEFAULT_H.min((m.height() as f32 / s - 24.0).max(440.0)));
        let (w, h) = ((w_dip * s).round() as i32, (h_dip * s).round() as i32);
        let (left, top) = match self.custom_pos {
            Some((dx, dy)) => clamp_origin(m, w, h, m.left + (dx * s).round() as i32, m.top + (dy * s).round() as i32),
            None => (m.left + (m.width() - w) / 2, m.top + (m.height() - h) / 2),
        };
        RectI { left, top, right: left + w, bottom: top + h }
    }

    pub(super) fn set_hwnd_rect(&mut self, rect: RectI, surface_w: f32, surface_h: f32) {
        let _ = self.visual.set_backdrop_visible(false);
        let size_changed = self.wheel_rect.width() as f32 != surface_w || self.wheel_rect.height() as f32 != surface_h;
        if size_changed || self.rect == RectI::default() {
            let _ = self.visual.resize_content(&self.dev, surface_w, surface_h);
            self.visual.snap_content_next_shape();
            let _ = self.visual.set_shape(Vector2 { x: surface_w, y: surface_h }, Vector2::default(), 0.0, None, 0.0, false);
        }
        if self.rect != rect {
            self.rect = rect;
            unsafe { let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), rect.left, rect.top, rect.width(), rect.height(), SWP_NOACTIVATE); }
        }
    }

    pub(super) fn place(&mut self) {
        let r = self.wheel_rect_for();
        let (sw, sh) = (r.width() as f32, r.height() as f32);
        let _ = self.visual.resize_content(&self.dev, sw, sh);
        self.visual.snap_content_next_shape();
        let _ = self.visual.set_shape(Vector2 { x: sw, y: sh }, Vector2::default(), 0.0, None, 0.0, false);
        self.wheel_rect = r;
        if self.rect != r {
            self.rect = r;
            unsafe { let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), r.left, r.top, r.width(), r.height(), SWP_NOACTIVATE); }
        }
    }

    fn fold_plan_for(&self, wheel: RectI) -> FoldPlan {
        let s = self.monitor.scale.max(1.0);
        let pill = effective_pill_rect(self.pill_rect, self.monitor.rect, s);
        let hub_dip = wheel_center(wheel.width() as f32 / s, wheel.height() as f32 / s);
        compute_fold_plan(wheel, pill, hub_dip, s)
    }

    pub(super) fn set_open(&mut self, open: bool) {
        if (open && self.open) || (!open && (!self.open || self.anim_phase == AnimPhase::Closing)) { return; }
        if open && (self.paused || !self.cfg.sidebar.enabled || self.panels.is_empty()) { return; }
        self.open = open;
        if open {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_FOLD_DONE);
                let _ = KillTimer(Some(self.hwnd), TIMER_MERGE_PULSE);
                let held = ((GetAsyncKeyState(i32::from(VK_LBUTTON.0)) | GetAsyncKeyState(i32::from(VK_RBUTTON.0))) as u16 & 0x8000) != 0;
                self.was_ext_down = held;
            }
            overlay::set_click_through(self.hwnd, false);
            (self.hovered_wedge, self.active_modal, self.modal_anim, self.modal_leave_at, self.wheel_frame, self.slider_drag) = (None, None, 0.0, None, None, None);
            (self.lens, self.entered_body, self.opened_at_ms) = (Lens::default(), false, unsafe { GetTickCount64() });
            let mut ctx = Ctx { cfg: &self.cfg, tx: &self.tx, hwnd: self.hwnd, dev: &self.dev };
            for p in &mut self.panels { p.on_open(&mut ctx); }
            let wheel = self.wheel_rect_for();
            self.set_hwnd_rect(wheel, wheel.width() as f32, wheel.height() as f32);
            self.wheel_rect = wheel;
            let _ = self.visual.reset_root_transform();
            self.redraw();
            if animations_on() {
                let plan = self.fold_plan_for(wheel);
                self.anim_phase = AnimPhase::Opening;
                self.set_hwnd_rect(plan.union, wheel.width() as f32, wheel.height() as f32);
                let ms = (UNFOLD_IN_MS as f32 * self.pace().min(1.1)).round() as i64;
                let _ = self.visual.unfold_from_pill(plan.hub_px, plan.end_off, plan.start_off, plan.pill_scale, ms);
                unsafe { SetTimer(Some(self.hwnd), TIMER_FOLD_DONE, (ms + 65) as u32, None); }
            } else {
                self.anim_phase = AnimPhase::Idle;
            }
            unsafe { let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); SetTimer(Some(self.hwnd), TIMER_REFRESH, REFRESH_MS, None); }
        } else {
            (self.manual_open, self.drag, self.slider_drag, self.hover_x, self.merged_sent) = (false, None, None, None, false);
            overlay::set_click_through(self.hwnd, true);
            self.hover.set_pointer(None);
            self.apply_hover();
            let mut ctx = Ctx { cfg: &self.cfg, tx: &self.tx, hwnd: self.hwnd, dev: &self.dev };
            for p in &mut self.panels { p.on_close(&mut ctx); }
            unsafe { let _ = KillTimer(Some(self.hwnd), TIMER_REFRESH); let _ = KillTimer(Some(self.hwnd), TIMER_FOLD_DONE); }
            if animations_on() && self.wheel_rect.width() > 0 {
                let plan = self.fold_plan_for(self.wheel_rect);
                self.anim_phase = AnimPhase::Closing;
                self.set_hwnd_rect(plan.union, self.wheel_rect.width() as f32, self.wheel_rect.height() as f32);
                let ms = (FOLD_OUT_MS as f32 * self.pace().min(1.1)).round() as i64;
                let _ = self.visual.fold_into_pill(plan.hub_px, plan.start_off, plan.end_off, plan.pill_scale, ms);
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_MERGE_PULSE, (ms - 35).max(80) as u32, None);
                    SetTimer(Some(self.hwnd), TIMER_FOLD_DONE, (ms + 65) as u32, None);
                }
            } else {
                self.finish_close();
            }
        }
        (self.leave_at, self.edge_dwell_start) = (None, None);
        self.sync_timers();
    }

    pub(super) fn emit_merge_pulse(&mut self) {
        unsafe { let _ = KillTimer(Some(self.hwnd), TIMER_MERGE_PULSE); }
        if !self.merged_sent {
            self.merged_sent = true;
            self.tx.send(AppEvent::SidebarMerged);
        }
    }

    pub(super) fn finish_close(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_FOLD_DONE);
            let _ = KillTimer(Some(self.hwnd), TIMER_MERGE_PULSE);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.anim_phase = AnimPhase::Idle;
        if !self.open {
            self.emit_merge_pulse();
            let _ = self.visual.reset_root_transform();
            let _ = self.visual.set_ctrl_glass(None);
            let _ = self.visual.set_modal_glass(None);
            overlay::set_click_through(self.hwnd, false);
            (self.hovered_wedge, self.active_modal, self.modal_anim, self.modal_leave_at, self.wheel_frame, self.slider_drag) = (None, None, 0.0, None, None, None);
            self.lens = Lens::default();
            self.rect = RectI::default();
        }
    }

    pub(super) fn on_anim_done(&mut self) {
        match self.anim_phase {
            AnimPhase::Opening => {
                unsafe { let _ = KillTimer(Some(self.hwnd), TIMER_FOLD_DONE); }
                self.anim_phase = AnimPhase::Idle;
                if self.open {
                    let _ = self.visual.reset_root_transform();
                    self.place();
                }
            }
            AnimPhase::Closing => self.finish_close(),
            AnimPhase::Idle => {}
        }
    }

    pub(super) fn check_outside_click(&mut self, pt_x: i32, pt_y: i32) -> bool {
        if !self.open || !self.cfg.sidebar.click_outside_close || self.drag.is_some() || self.slider_drag.is_some() {
            return false;
        }
        let raw = unsafe { (GetAsyncKeyState(i32::from(VK_LBUTTON.0)) | GetAsyncKeyState(i32::from(VK_RBUTTON.0))) as u16 };
        let (held, tapped) = ((raw & 0x8000) != 0, (raw & 0x0001) != 0);
        let s = self.monitor.scale.max(1.0);
        let on_ui = self.wheel_rect.contains(pt_x, pt_y)
            && self.pointer_on_interactive((pt_x - self.wheel_rect.left) as f32 / s, (pt_y - self.wheel_rect.top) as f32 / s);
        let fresh = (held || tapped) && !self.was_ext_down;
        if fresh && !on_ui && unsafe { GetTickCount64() }.saturating_sub(self.opened_at_ms) >= 50 {
            self.was_ext_down = true;
            self.set_open(false);
            return true;
        }
        self.was_ext_down = held;
        false
    }

    pub(super) fn poll_ext_click(&mut self) {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_ok() { let _ = self.check_outside_click(pt.x, pt.y); }
    }
}
