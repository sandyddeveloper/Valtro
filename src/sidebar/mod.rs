//! Centered Half-Circle Radial Wheel with connected hover/click widget modals.

pub mod fold;
mod host;
mod kbd;
mod modal;
#[cfg(test)]
mod tests;
mod wheel;
mod window;

use std::sync::Once;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, IDC_ARROW, LoadCursorW, RegisterClassExW, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use window::{ENV, HOST, SidebarEnv, destroy_if_closed, new_host, wndproc};
use crate::config::{Config, OpenOn};
use crate::controls::bt_panel::BtGridPanel;
use crate::dev::panel::DevPanel;
use crate::events::{AppEvent, EventSender};
use crate::layout::RectI;
use crate::monitors::MonitorInfo;
use crate::network::markets_panel::MarketsPanel;
use crate::network::panel::NetworkPanel;
use crate::panels::{Ctx, Panel, PanelId};
use crate::render::device::RenderDevice;
use crate::vitals::panel::VitalsPanel;
use crate::widgets::eyecare_panel::EyeCarePanel;

const CLASS: PCWSTR = w!("ValtroSidebar");

pub(super) fn create_hwnd() -> Result<HWND> {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(inst) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(wndproc), hInstance: inst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: CLASS, ..Default::default()
        };
        RegisterClassExW(&wc);
    });
    unsafe {
        let inst = GetModuleHandleW(None)?;
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            CLASS, PCWSTR::null(), WS_POPUP, 0, 0, 1, 1, None, None, Some(inst.into()), None,
        )?;
        crate::render::enable_host_backdrop(hwnd);
        Ok(hwnd)
    }
}

pub(super) fn desired_ids(cfg: &Config) -> Vec<PanelId> {
    let s = &cfg.sidebar;
    if !s.enabled { return Vec::new(); }
    s.resolved_order()
        .into_iter()
        .filter(|name| s.place_of(name).shows_sidebar())
        .filter_map(|name| PanelId::from_config_name(&name))
        .collect()
}

pub(super) fn make_panel(id: PanelId) -> Box<dyn Panel> {
    match id {
        PanelId::Markets => Box::new(MarketsPanel::new()),
        PanelId::Network => Box::new(NetworkPanel::new()),
        PanelId::BtGrid => Box::new(BtGridPanel::new()),
        PanelId::EyeCare => Box::new(EyeCarePanel::new()),
        PanelId::Dev => Box::new(DevPanel::new()),
        PanelId::Vitals => Box::new(VitalsPanel::new()),
        _ => Box::new(MarketsPanel::new()),
    }
}

fn open_lazy(manual: bool) {
    let snap = ENV.with(|e| {
        e.borrow().as_ref().map(|x| (x.cfg.clone(), x.dev.clone(), x.tx.clone(), x.monitor.clone(), x.pill_rect, x.paused, x.custom_pos))
    });
    let Some((cfg, dev, tx, monitor, pill_rect, paused, custom_pos)) = snap else { return };
    if paused || !cfg.sidebar.enabled || desired_ids(&cfg).is_empty() { return; }
    HOST.with(|cell| {
        let Ok(mut b) = cell.try_borrow_mut() else { return };
        if b.is_none() {
            *b = new_host(&cfg, &dev, &tx, monitor.clone());
            if let Some(h) = b.as_mut() {
                (h.pill_rect, h.paused, h.custom_pos) = (pill_rect, paused, custom_pos);
                h.sync(&cfg, monitor);
            }
        }
        if let Some(h) = b.as_mut() {
            if manual && !h.open {
                h.manual_open = true;
                h.allow_keyboard_focus();
            }
            h.set_open(!h.open);
        }
    });
    destroy_if_closed();
}

pub fn sync(cfg: &Config, dev: &RenderDevice, tx: &EventSender, monitor: MonitorInfo, pill_rect: RectI) {
    ENV.with(|e| {
        let mut b = e.borrow_mut();
        let (paused, dwell, pos) = b.as_ref().map_or((false, None, None), |x| (x.paused, x.edge_dwell_start, x.custom_pos));
        *b = Some(SidebarEnv { cfg: cfg.clone(), dev: dev.clone(), tx: tx.clone(), monitor: monitor.clone(), pill_rect, paused, edge_dwell_start: dwell, custom_pos: pos });
    });
    HOST.with(|cell| {
        if let Some(h) = cell.borrow_mut().as_mut() {
            h.pill_rect = pill_rect;
            h.sync(cfg, monitor);
        }
    });
    destroy_if_closed();
}

pub fn set_pill_rect(pill_rect: RectI) {
    ENV.with(|e| { if let Some(x) = e.borrow_mut().as_mut() { x.pill_rect = pill_rect; } });
    HOST.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() { h.pill_rect = pill_rect; }
    });
}

pub fn toggle() { open_lazy(false); }
pub fn toggle_from_pill() { open_lazy(true); }

pub fn is_open() -> bool {
    HOST.with(|cell| cell.try_borrow().ok().and_then(|b| b.as_ref().map(|h| h.open)).unwrap_or(false))
}

pub fn set_paused(paused: bool) {
    ENV.with(|e| { if let Some(x) = e.borrow_mut().as_mut() { x.paused = paused; if paused { x.edge_dwell_start = None; } } });
    HOST.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() {
            h.paused = paused;
            if paused { h.set_open(false); }
        }
    });
    destroy_if_closed();
}

pub fn on_cursor(pt_x: i32, pt_y: i32, now_ms: u64, presence_blocks: bool) {
    if is_open() {
        HOST.with(|cell| {
            if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() {
                if h.check_outside_click(pt_x, pt_y) { return; }
                let m = h.monitor.rect;
                let on_edge = (pt_x <= m.left + 4 || pt_x >= m.right - 4) && pt_y >= m.top + 48 && pt_y <= m.bottom - 48;
                let inside = h.wheel_rect.contains(pt_x, pt_y);
                if inside { (h.manual_open, h.entered_body) = (false, true); }
                let travel_grace = !h.entered_body && now_ms.saturating_sub(h.opened_at_ms) < 1600;
                if inside || on_edge || h.manual_open || h.custom_pos.is_some() || travel_grace {
                    h.leave_at = None;
                } else {
                    let left = *h.leave_at.get_or_insert(now_ms);
                    if now_ms.saturating_sub(left) >= u64::from(h.cfg.island.collapse_delay_ms.clamp(120, 220)) {
                        h.set_open(false);
                    }
                }
            }
        });
        destroy_if_closed();
        return;
    }
    let want_open = ENV.with(|e| {
        let mut b = e.borrow_mut();
        let Some(x) = b.as_mut() else { return false };
        if x.paused || presence_blocks || !x.cfg.sidebar.enabled || x.cfg.sidebar.open_on != OpenOn::Hover || desired_ids(&x.cfg).is_empty() {
            x.edge_dwell_start = None;
            return false;
        }
        let m = x.monitor.rect;
        let on_edge = (pt_x <= m.left + 1 || pt_x >= m.right - 2) && pt_y >= m.top + 140 && pt_y <= m.bottom - 140;
        if on_edge {
            let start = *x.edge_dwell_start.get_or_insert(now_ms);
            if now_ms.saturating_sub(start) >= u64::from(x.cfg.island.hover_delay_ms).max(450) {
                x.edge_dwell_start = None;
                return true;
            }
        } else {
            x.edge_dwell_start = None;
        }
        false
    });
    if want_open { open_lazy(false); }
}

pub fn on_event(e: &AppEvent) {
    HOST.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() {
            let mut dirty = false;
            for p in &mut h.panels {
                let mut ctx = Ctx { cfg: &h.cfg, tx: &h.tx, hwnd: h.hwnd, dev: &h.dev };
                dirty |= p.on_event(e, &mut ctx);
            }
            if dirty && h.open { h.redraw(); }
        }
    });
}

pub fn shutdown() {
    ENV.with(|e| { *e.borrow_mut() = None; });
    HOST.with(|cell| {
        if let Some(h) = cell.borrow_mut().take() { unsafe { let _ = DestroyWindow(h.hwnd); } }
    });
}
