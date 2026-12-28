//! Win32 message loop & HWND creation for the Option B Floating Corner Toast Stack.

use std::cell::RefCell;
use std::sync::Once;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, IDC_ARROW, LoadCursorW, RegisterClassExW, WM_CAPTURECHANGED,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use super::toast_host::{HOST, TIMER_TICK};
use super::toast_images;
use crate::config::Config;
use crate::events::EventSender;
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;

pub(super) type ToastEnv = (Config, RenderDevice, EventSender, MonitorInfo);

thread_local! {
    static ENV: RefCell<Option<ToastEnv>> = const { RefCell::new(None) };
}

pub(super) fn set_env(cfg: &Config, dev: &RenderDevice, tx: &EventSender, monitor: &MonitorInfo) {
    ENV.with(|e| { *e.borrow_mut() = Some((cfg.clone(), dev.clone(), tx.clone(), monitor.clone())); });
}

pub(super) fn get_env() -> Option<ToastEnv> {
    ENV.with(|e| e.borrow().clone())
}

pub(super) fn clear_env() {
    ENV.with(|e| { *e.borrow_mut() = None; });
}

pub(super) fn destroy_if_hidden() {
    let hwnd = HOST.with(|cell| {
        let mut b = cell.borrow_mut();
        if b.as_ref().is_some_and(|h| !h.visible) { b.take().map(|h| h.hwnd) } else { None }
    });
    if let Some(hwnd) = hwnd {
        toast_images::release_idle();
        unsafe { let _ = DestroyWindow(hwnd); }
    }
}

const CLASS: PCWSTR = w!("ValtroNotifToast");
const WM_MOUSELEAVE: u32 = 0x02A3;

pub(super) fn create_hwnd() -> Result<HWND> {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(inst) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: inst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
    });
    unsafe {
        let inst = GetModuleHandleW(None)?;
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            CLASS,
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(inst.into()),
            None,
        )?;
        crate::render::enable_host_backdrop(hwnd);
        Ok(hwnd)
    }
}

pub(super) unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = HOST.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() && h.hwnd == hwnd {
            match msg {
                WM_TIMER if wp.0 == TIMER_TICK => { h.on_tick(); return true; }
                WM_MOUSEMOVE => { h.on_move(lp); return true; }
                WM_MOUSELEAVE => { h.on_leave(); return true; }
                WM_LBUTTONDOWN => { h.on_down(lp); return true; }
                WM_LBUTTONUP => { h.on_up(lp); return true; }
                WM_CAPTURECHANGED => { h.on_capture_changed(); return true; }
                _ => {}
            }
        }
        false
    });
    if handled {
        destroy_if_hidden();
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}
