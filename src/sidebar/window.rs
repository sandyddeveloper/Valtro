//! Win32 message loop & window lifecycle for Sidebar (`HOST` thread-local + `wndproc`).

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, GetCursorPos, HWND_TOPMOST, MA_NOACTIVATE, SWP_NOACTIVATE, SWP_NOSIZE, SetWindowPos,
    WM_CAPTURECHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_TIMER,
};

use super::create_hwnd;
use super::host::{AnimPhase, SidebarHost};
use super::wheel::{WheelCmd, WheelHit};
use crate::config::Config;
use crate::events::{EventSender, WM_APP_ANIM_DONE};
use crate::layout::RectI;
use crate::monitors::MonitorInfo;
use crate::panels::Ctx;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::render::snow::WinterSnow;
use crate::taskbar::lens::Lens;
use crate::ui::hover::Hover;
use crate::ui::painter::TextCache;
use crate::vitals::actions::VitalsAction;

const WM_MOUSELEAVE: u32 = 0x02A3;
pub(super) const TIMER_REFRESH: usize = 91;
pub(super) const TIMER_SNOW: usize = 92;
pub(super) const TIMER_ANIM: usize = 93;
pub(super) const TIMER_EXT_CLICK: usize = 94;
pub(super) const TIMER_MERGE_PULSE: usize = 95;
pub(super) const TIMER_FOLD_DONE: usize = 96;
const SNOW_MS: u32 = 50;

pub(super) struct SidebarEnv {
    pub cfg: Config,
    pub dev: RenderDevice,
    pub tx: EventSender,
    pub monitor: MonitorInfo,
    pub pill_rect: RectI,
    pub paused: bool,
    pub edge_dwell_start: Option<u64>,
    pub custom_pos: Option<(f32, f32)>,
}

thread_local! {
    pub(super) static ENV: RefCell<Option<SidebarEnv>> = const { RefCell::new(None) };
    pub(super) static HOST: RefCell<Option<SidebarHost>> = const { RefCell::new(None) };
}

pub(super) fn destroy_if_closed() {
    let closed = HOST.with(|cell| {
        let mut b = cell.borrow_mut();
        if b.as_ref().is_some_and(|h| !h.open && h.anim_phase == AnimPhase::Idle) {
            b.take().map(|h| (h.hwnd, h.custom_pos))
        } else {
            None
        }
    });
    if let Some((hwnd, pos)) = closed {
        ENV.with(|e| { if let Some(env) = e.borrow_mut().as_mut() { env.custom_pos = pos; } });
        unsafe { let _ = DestroyWindow(hwnd); }
    }
}

pub(super) fn clamp_origin(m: RectI, w: i32, h: i32, x: i32, y: i32) -> (i32, i32) {
    (x.clamp(m.left + 6, (m.right - w - 6).max(m.left + 6)), y.clamp(m.top + 6, (m.bottom - h - 6).max(m.top + 6)))
}

fn slider_action(base: &crate::ui::hit::Action, rect: crate::layout::RectF, x: f32, done: bool) -> Option<crate::ui::hit::Action> {
    let f = ((x - rect.x) / rect.w.max(1.0)).clamp(0.0, 1.0);
    match base {
        crate::ui::hit::Action::Vitals(VitalsAction::FanSlider) => Some(crate::ui::hit::Action::Vitals(VitalsAction::SlideFan(f, done))),
        _ => None,
    }
}

pub(super) unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE { return LRESULT(MA_NOACTIVATE as isize); }
    let handled = HOST.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() && h.hwnd == hwnd {
            let mut pt = POINT::default();
            match msg {
                WM_KEYDOWN if h.open => return h.on_key(wp.0 as u16),
                WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                    let (x, y) = h.dip_at(lp);
                    let hit = h.hit_kind(x, y);
                    if matches!(hit, WheelHit::Cmd(WheelCmd::Close))
                        || (h.cfg.sidebar.click_outside_close && matches!(hit, WheelHit::None) && !h.in_modal(x, y))
                    {
                        h.set_open(false);
                        return true;
                    }
                    if msg == WM_RBUTTONDOWN { return true; }
                    if let Some(idx) = h.active_modal
                        && let Some(frame) = &h.wheel_frame
                        && frame.modal.is_some_and(|m| m.contains(x, y))
                        && let Some(hr) = frame.modal_hits.iter().rev().find(|hr| hr.drag && hr.rect.contains(x, y))
                    {
                        h.slider_drag = Some((h.panels[idx].id(), hr.action.clone(), hr.rect));
                        unsafe { SetCapture(hwnd); }
                        if let Some(act) = slider_action(&hr.action, hr.rect, x, false) {
                            let mut ctx = Ctx { cfg: &h.cfg, tx: &h.tx, hwnd: h.hwnd, dev: &h.dev };
                            if h.panels[idx].on_action(&act, &mut ctx) { h.redraw(); }
                        }
                        return true;
                    }
                    let drag_ok = matches!(hit, WheelHit::Hub)
                        || (!h.cfg.sidebar.click_outside_close && !h.pointer_on_interactive(x, y));
                    if drag_ok && unsafe { GetCursorPos(&mut pt) }.is_ok() {
                        h.drag = Some(((pt.x - h.rect.left, pt.y - h.rect.top), pt, false));
                        unsafe { SetCapture(hwnd); }
                    }
                    return true;
                }
                WM_MOUSEMOVE => {
                    if let Some((pid, ref base_act, rect)) = h.slider_drag.clone() {
                        let (x, _) = h.dip_at(lp);
                        if let Some(act) = slider_action(base_act, rect, x, false)
                            && let Some(pnl) = h.panels.iter_mut().find(|p| p.id() == pid)
                            && pnl.on_action(&act, &mut Ctx { cfg: &h.cfg, tx: &h.tx, hwnd: h.hwnd, dev: &h.dev })
                        { h.redraw(); }
                        return true;
                    }
                    if let Some(((gx, gy), start_pt, ref mut moved)) = h.drag {
                        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                            if (pt.x - start_pt.x).abs() + (pt.y - start_pt.y).abs() >= 4 { *moved = true; }
                            if *moved {
                                let (nl, nt) = clamp_origin(h.monitor.rect, h.rect.width(), h.rect.height(), pt.x - gx, pt.y - gy);
                                let (s, m) = (h.monitor.scale.max(1.0), h.monitor.rect);
                                h.rect = RectI { left: nl, top: nt, right: nl + h.rect.width(), bottom: nt + h.rect.height() };
                                h.wheel_rect = h.rect;
                                h.custom_pos = Some(((nl - m.left) as f32 / s, (nt - m.top) as f32 / s));
                                unsafe { let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), nl, nt, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE); }
                            }
                        }
                        return true;
                    }
                    (h.leave_at, h.manual_open, h.entered_body) = (None, false, true);
                    if !h.tracking_leave {
                        let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        h.tracking_leave = unsafe { TrackMouseEvent(&mut tme).is_ok() };
                    }
                    let (x, y) = h.dip_at(lp);
                    (h.hover_x, _) = (Some(x), h.hover.set_pointer(Some((x, y))));
                    h.apply_hover();
                    h.update_pointer(x, y);
                    return true;
                }
                WM_CAPTURECHANGED => { h.drag = None; h.slider_drag = None; return true; }
                WM_MOUSELEAVE => {
                    (h.tracking_leave, h.hover_x, h.hovered_wedge, h.lens.on) = (false, None, None, false);
                    if h.cfg.sidebar.trigger.allows_hover() && h.active_modal.is_some() { h.modal_leave_at = Some(unsafe { GetTickCount64() }); }
                    h.hover.set_pointer(None);
                    h.apply_hover();
                    h.redraw();
                    h.sync_timers();
                    return true;
                }
                WM_LBUTTONUP => {
                    if let Some((pid, base_act, rect)) = h.slider_drag.take() {
                        unsafe { let _ = ReleaseCapture(); }
                        let (x, _) = h.dip_at(lp);
                        if let Some(act) = slider_action(&base_act, rect, x, true)
                            && let Some(pnl) = h.panels.iter_mut().find(|p| p.id() == pid)
                            && pnl.on_action(&act, &mut Ctx { cfg: &h.cfg, tx: &h.tx, hwnd: h.hwnd, dev: &h.dev })
                        { h.redraw(); }
                        return true;
                    }
                    let was_moved = h.drag.take().map(|(_, _, m)| m);
                    if was_moved.is_some() { unsafe { let _ = ReleaseCapture(); } }
                    if !was_moved.unwrap_or(false) { h.on_click(lp); }
                    return true;
                }
                WM_APP_ANIM_DONE => { h.on_anim_done(); return true; }
                WM_TIMER if wp.0 == TIMER_EXT_CLICK && h.open => { h.poll_ext_click(); return true; }
                WM_TIMER if wp.0 == TIMER_MERGE_PULSE => { h.emit_merge_pulse(); return true; }
                WM_TIMER if wp.0 == TIMER_FOLD_DONE => { h.on_anim_done(); return true; }
                WM_TIMER if wp.0 == TIMER_ANIM && h.open => { h.step_anim(); return true; }
                WM_TIMER if wp.0 == TIMER_SNOW && h.open => {
                    let on = h.snow_on();
                    WinterSnow::step_accumulation(&mut h.snow_acc, on, h.hover_x.is_some(), SNOW_MS as f32 / 1000.0);
                    h.redraw();
                    return true;
                }
                WM_TIMER if wp.0 == TIMER_REFRESH && h.open && h.drag.is_none() => {
                    if let Some(at) = h.modal_leave_at && h.cfg.sidebar.trigger.allows_hover() && unsafe { GetTickCount64() }.saturating_sub(at) >= 140 {
                        (h.active_modal, h.modal_leave_at) = (None, None);
                        h.sync_timers();
                    }
                    h.redraw();
                    return true;
                }
                _ => {}
            }
        }
        false
    });
    if handled {
        destroy_if_closed();
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

pub(super) fn new_host(cfg: &Config, dev: &RenderDevice, tx: &EventSender, monitor: MonitorInfo) -> Option<SidebarHost> {
    let hwnd = create_hwnd().ok()?;
    let mut visual = IslandVisual::new(dev, hwnd).ok()?;
    visual.content_from_island();
    Some(SidebarHost {
        hwnd, visual, dev: dev.clone(), text: TextCache::default(), tx: tx.clone(), cfg: cfg.clone(), monitor,
        pill_rect: RectI::default(), panels: Vec::new(), lens: Lens::default(), anim_timer_on: false,
        ext_watch_on: false, anim_phase: AnimPhase::Idle, merged_sent: false, hovered_wedge: None, kbd_focus: None,
        active_modal: None, modal_anim: 0.0, modal_leave_at: None, wheel_frame: None, slider_drag: None,
        hover: Hover::default(), open: false, manual_open: false, entered_body: false, opened_at_ms: 0, paused: false,
        tracking_leave: false, edge_dwell_start: None, leave_at: None, wheel_rect: RectI::default(), rect: RectI::default(),
        drag: None, custom_pos: None, snow_acc: 0.65, snow_timer_on: false, hover_x: None, was_ext_down: false,
    })
}
