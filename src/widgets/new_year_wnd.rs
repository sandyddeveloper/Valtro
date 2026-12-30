//! Win32 HWND lifecycle, desktop-only visibility, and 30 FPS timer for the New Year aura card.

use std::cell::{Cell, RefCell};
use std::sync::Once;

use chrono::Local;
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_ARROW, KillTimer,
    LoadCursorW, MA_NOACTIVATE, RegisterClassExW, SPI_GETWORKAREA, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SetTimer, SetWindowPos, ShowWindow, SystemParametersInfoW, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use super::new_year::{ANIM_MS, CARD_H, CARD_W, NewYearHost, TIMER_TICK, is_season};
use crate::config::Config;
use crate::layout::RectI;
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::ui::painter::TextCache;
use crate::window::foreground;

const CLASS: PCWSTR = w!("ValtroNewYear");
const WM_MOUSELEAVE: u32 = 0x02A3;

thread_local! {
    static ENV: RefCell<Option<(Config, RenderDevice, MonitorInfo, bool)>> = const { RefCell::new(None) };
    static HOST: RefCell<Option<NewYearHost>> = const { RefCell::new(None) };
    static DISMISSED: Cell<bool> = const { Cell::new(false) };
    static FORCED: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn work_area_for(mon: RectI) -> RectI {
    let mut r = RECT::default();
    if unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut r).cast()), Default::default()) }.is_ok() {
        let wa = RectI { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
        if wa.right > mon.left && wa.left < mon.right && wa.bottom > mon.top && wa.top < mon.bottom {
            return wa;
        }
    }
    mon
}

fn create_hwnd() -> Result<HWND> {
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

pub fn toggle_force() {
    let next = !FORCED.get();
    FORCED.set(next);
    if next { DISMISSED.set(false); }
    on_foreground();
}

pub fn on_foreground() {
    if let Some((cfg, dev, mon, paused)) = ENV.with(|e| e.borrow().clone()) {
        sync(&cfg, &dev, mon, paused);
    }
}

pub fn sync(cfg: &Config, dev: &RenderDevice, monitor: MonitorInfo, paused: bool) {
    ENV.with(|e| { *e.borrow_mut() = Some((cfg.clone(), dev.clone(), monitor.clone(), paused)); });
    let desktop_clear = foreground::desktop_clear(monitor.rect);
    let season_want = cfg.general.new_year_countdown && !DISMISSED.get() && is_season(Local::now().naive_local());
    let want = !paused && desktop_clear && (season_want || FORCED.get());
    if !want {
        let hwnd = HOST.with(|cell| cell.borrow_mut().take().map(|h| h.hwnd));
        if let Some(hwnd) = hwnd { unsafe { let _ = KillTimer(Some(hwnd), TIMER_TICK); let _ = ShowWindow(hwnd, SW_HIDE); let _ = DestroyWindow(hwnd); } }
        return;
    }
    HOST.with(|cell| {
        let Ok(mut b) = cell.try_borrow_mut() else { return };
        if b.is_none() && let Ok(hwnd) = create_hwnd() && let Ok(mut visual) = IslandVisual::new(dev, hwnd) {
            visual.content_from_island();
            let _ = visual.set_theme(cfg.active_theme());
            *b = Some(NewYearHost {
                hwnd, visual, dev: dev.clone(), text: TextCache::default(), cfg: cfg.clone(),
                monitor: monitor.clone(), rect: RectI::default(), close_rect: Default::default(),
                hover_close: false, visible: false,
            });
        }
        if let Some(h) = b.as_mut() {
            (h.cfg, h.monitor) = (cfg.clone(), monitor);
            let _ = h.visual.set_theme(cfg.active_theme());
            let r = h.target_rect();
            let s = h.monitor.scale.max(1.0);
            if h.rect != r {
                h.rect = r;
                let _ = h.visual.resize_content(&h.dev, CARD_W * s, CARD_H * s);
                let _ = h.visual.set_shape(Vector2 { x: CARD_W * s, y: CARD_H * s }, Vector2::default(), 18.0 * s, None, 0.0, false);
                unsafe { let _ = SetWindowPos(h.hwnd, Some(HWND_TOPMOST), r.left, r.top, r.width(), r.height(), SWP_NOACTIVATE); }
            }
            if !h.visible {
                h.visible = true;
                let _ = h.visual.set_backdrop_visible(true);
                let _ = h.visual.set_visible(true);
                unsafe {
                    let _ = ShowWindow(h.hwnd, SW_SHOWNOACTIVATE);
                    let _ = SetTimer(Some(h.hwnd), TIMER_TICK, ANIM_MS, None);
                }
            }
            h.redraw();
        }
    });
}

fn destroy_host() {
    let hwnd = HOST.with(|cell| cell.borrow_mut().take().map(|h| h.hwnd));
    if let Some(hwnd) = hwnd { unsafe { let _ = KillTimer(Some(hwnd), TIMER_TICK); let _ = DestroyWindow(hwnd); } }
}

pub fn shutdown() {
    ENV.with(|e| { *e.borrow_mut() = None; });
    destroy_host();
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE { return LRESULT(MA_NOACTIVATE as isize); }
    let mut dismiss_now = false;
    let handled = HOST.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() && h.hwnd == hwnd {
            match msg {
                WM_TIMER if wp.0 == TIMER_TICK => { h.redraw(); return true; }
                WM_MOUSEMOVE => {
                    let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    unsafe { let _ = TrackMouseEvent(&raw mut tme); }
                    let s = h.monitor.scale.max(1.0);
                    let (x, y) = ((lp.0 & 0xFFFF) as i16 as f32 / s, (lp.0 >> 16) as i16 as f32 / s);
                    let hov = h.close_rect.contains(x, y);
                    if hov != h.hover_close { h.hover_close = hov; h.redraw(); }
                    return true;
                }
                WM_MOUSELEAVE => {
                    if h.hover_close { h.hover_close = false; h.redraw(); }
                    return true;
                }
                WM_LBUTTONUP => {
                    let s = h.monitor.scale.max(1.0);
                    let (x, y) = ((lp.0 & 0xFFFF) as i16 as f32 / s, (lp.0 >> 16) as i16 as f32 / s);
                    if h.close_rect.contains(x, y) { dismiss_now = true; }
                    return true;
                }
                _ => {}
            }
        }
        false
    });
    if dismiss_now {
        DISMISSED.set(true);
        FORCED.set(false);
        destroy_host();
    }
    if handled { return LRESULT(0); }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}
