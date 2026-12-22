//! Win32 message loop & HWND creation for the Desktop Sticky Paper Todo overlay.

use std::sync::Once;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, HWND_TOPMOST, IDC_ARROW, KillTimer, LoadCursorW,
    MA_NOACTIVATE, RegisterClassExW, SWP_NOACTIVATE, SWP_NOSIZE, SetWindowPos, WM_CAPTURECHANGED,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use super::sticky::{CELEBRATE_MS, HOST, Phase, TIMER_CELEBRATE, TIMER_FOLD_DONE};
use crate::events::WM_APP_ANIM_DONE;
use crate::layout::RectI;

const CLASS: PCWSTR = w!("ValtroStickyTodo");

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

pub(super) unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE { return LRESULT(MA_NOACTIVATE as isize); }
    HOST.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() && h.hwnd == hwnd {
            let mut pt = POINT::default();
            match msg {
                WM_LBUTTONDOWN => {
                    let (x, y) = h.dip_at(lp);
                    if h.hits.iter().any(|(r, _)| r.contains(x, y)) { return LRESULT(0); }
                    if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                        h.drag = Some(((pt.x - h.paper_rect.left, pt.y - h.paper_rect.top), pt, false));
                        unsafe { SetCapture(hwnd); }
                    }
                    return LRESULT(0);
                }
                WM_MOUSEMOVE => {
                    if let Some(((gx, gy), start, ref mut moved)) = h.drag && unsafe { GetCursorPos(&mut pt) }.is_ok() {
                        if (pt.x - start.x).abs() + (pt.y - start.y).abs() >= 4 { *moved = true; }
                        if *moved {
                            let (s, m) = (h.monitor.scale.max(1.0), h.monitor.rect);
                            let nl = (pt.x - gx).clamp(m.left + 8, (m.right - h.paper_rect.width() - 8).max(m.left + 8));
                            let nt = (pt.y - gy).clamp(m.top + 8, (m.bottom - h.paper_rect.height() - 8).max(m.top + 8));
                            h.paper_rect = RectI { left: nl, top: nt, right: nl + h.paper_rect.width(), bottom: nt + h.paper_rect.height() };
                            h.hwnd_rect = h.paper_rect;
                            h.custom_pos = Some(((nl - m.left) as f32 / s, (nt - m.top) as f32 / s));
                            unsafe { let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), nl, nt, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE); }
                        }
                    }
                    return LRESULT(0);
                }
                WM_CAPTURECHANGED => { h.drag = None; return LRESULT(0); }
                WM_LBUTTONUP => {
                    let moved = h.drag.take().map(|(_, _, m)| m).unwrap_or(false);
                    unsafe { let _ = ReleaseCapture(); }
                    if !moved { h.on_click(lp); }
                    return LRESULT(0);
                }
                WM_APP_ANIM_DONE | WM_TIMER if msg == WM_APP_ANIM_DONE || wp.0 == TIMER_FOLD_DONE => {
                    unsafe { let _ = KillTimer(Some(hwnd), TIMER_FOLD_DONE); }
                    if h.phase == Phase::Unfolding {
                        h.phase = Phase::Open;
                        let _ = h.visual.reset_root_transform();
                        h.paper_rect = h.target_rect();
                        h.sync_hwnd(h.paper_rect, h.paper_rect.width() as f32, h.paper_rect.height() as f32);
                    } else if h.phase == Phase::Folding {
                        h.finish_hide();
                    }
                    return LRESULT(0);
                }
                WM_TIMER if wp.0 == TIMER_CELEBRATE && h.phase == Phase::Trophy => {
                    if unsafe { GetTickCount64() }.saturating_sub(h.celebrate_start_ms) >= CELEBRATE_MS {
                        h.begin_fold_into_pill();
                    } else {
                        h.redraw();
                    }
                    return LRESULT(0);
                }
                _ => {}
            }
        }
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    })
}
