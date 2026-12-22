//! Win32 message loop & HWND creation for multi-card Desktop Sticky Paper Todo overlays.

use std::sync::Once;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, HWND_TOPMOST, IDC_ARROW, KillTimer, LoadCursorW,
    MA_NOACTIVATE, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE, SWP_NOSIZE, SetWindowPos, ShowWindow,
    WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_TIMER,
    WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use super::sticky::{CELEBRATE_MS, MANAGER, Phase, TIMER_CELEBRATE, TIMER_FOLD_DONE, destroy_all};
use super::sticky_draw::CardAction;
use super::sticky_layout::snap_card_pos;
use crate::events::WM_APP_ANIM_DONE;
use crate::layout::RectI;

const CLASS: PCWSTR = w!("ValtroStickyTodo");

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
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    let mut to_destroy = Vec::new();
    let handled = MANAGER.with(|cell| {
        let Ok(mut mgr) = cell.try_borrow_mut() else { return false };
        let Some(idx) = mgr.cards.iter().position(|c| c.hwnd == hwnd) else { return false };
        let mut pt = POINT::default();
        match msg {
            WM_LBUTTONDOWN => {
                let (x, y) = mgr.cards[idx].dip_at(lp);
                if let Some((_, CardAction::OpacitySlider(track))) = mgr.cards[idx].hits.iter().rev().find(|(r, _)| r.contains(x, y)).cloned() {
                    mgr.opacity_drag = Some((hwnd, track));
                    mgr.set_opacity_from_x(track, x);
                    unsafe { SetCapture(hwnd); }
                    return true;
                }
                if mgr.cards[idx].hits.iter().any(|(r, _)| r.contains(x, y)) {
                    return true;
                }
                if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                    let h = &mut mgr.cards[idx];
                    h.drag = Some(((pt.x - h.paper_rect.left, pt.y - h.paper_rect.top), pt, false));
                    unsafe { SetCapture(hwnd); }
                }
                true
            }
            WM_MOUSEMOVE => {
                if let Some((drag_hwnd, track)) = mgr.opacity_drag && drag_hwnd == hwnd {
                    let (x, _) = mgr.cards[idx].dip_at(lp);
                    mgr.set_opacity_from_x(track, x);
                    return true;
                }
                let moved_to = {
                    let h = &mut mgr.cards[idx];
                    if let Some(((gx, gy), start, ref mut moved)) = h.drag && unsafe { GetCursorPos(&mut pt) }.is_ok() {
                        if (pt.x - start.x).abs() + (pt.y - start.y).abs() >= 4 {
                            *moved = true;
                        }
                        if *moved {
                            let (s, work) = (h.monitor.scale.max(1.0), h.work_rect());
                            let (w_px, h_px) = (h.paper_rect.width(), h.paper_rect.height());
                            let raw_x = (pt.x - gx - work.left) as f32 / s;
                            let raw_y = (pt.y - gy - work.top) as f32 / s;
                            let (sx, sy) = snap_card_pos(raw_x, raw_y, w_px as f32 / s, h_px as f32 / s, work.width() as f32 / s, work.height() as f32 / s);
                            let nl = work.left + (sx * s).round() as i32;
                            let nt = work.top + (sy * s).round() as i32;
                            let was_dragging = h.dragging_now;
                            h.dragging_now = true;
                            h.paper_rect = RectI { left: nl, top: nt, right: nl + w_px, bottom: nt + h_px };
                            h.hwnd_rect = h.paper_rect;
                            unsafe { let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), nl, nt, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE); }
                            Some((h.todo_id, sx, sy, !was_dragging))
                        } else { None }
                    } else { None }
                };
                if let Some((id, sx, sy, need_redraw)) = moved_to {
                    mgr.layout.set_pos(id, sx, sy);
                    if need_redraw { mgr.redraw_all(); }
                }
                true
            }
            WM_CAPTURECHANGED => {
                if mgr.opacity_drag.is_some_and(|(d, _)| d == hwnd) { mgr.opacity_drag = None; }
                let was_dragging = mgr.cards[idx].dragging_now;
                mgr.cards[idx].drag = None;
                mgr.cards[idx].dragging_now = false;
                if was_dragging { mgr.redraw_all(); }
                true
            }
            WM_LBUTTONUP => {
                if mgr.opacity_drag.is_some_and(|(d, _)| d == hwnd) {
                    mgr.opacity_drag = None;
                    unsafe { let _ = ReleaseCapture(); }
                    mgr.layout.save();
                    return true;
                }
                let moved = mgr.cards[idx].drag.take().map(|(_, _, m)| m).unwrap_or(false);
                mgr.cards[idx].dragging_now = false;
                unsafe { let _ = ReleaseCapture(); }
                if moved {
                    mgr.layout.save();
                    mgr.redraw_all();
                } else {
                    mgr.handle_click(hwnd, lp);
                    to_destroy = mgr.remove_hidden_hwnds();
                }
                true
            }
            WM_APP_ANIM_DONE | WM_TIMER if msg == WM_APP_ANIM_DONE || wp.0 == TIMER_FOLD_DONE => {
                unsafe { let _ = KillTimer(Some(hwnd), TIMER_FOLD_DONE); }
                let phase = mgr.cards[idx].phase;
                if phase == Phase::Unfolding {
                    mgr.cards[idx].phase = Phase::Open;
                    let _ = mgr.cards[idx].visual.reset_root_transform();
                    let rect = mgr.cards[idx].paper_rect;
                    mgr.cards[idx].sync_hwnd(rect, rect.width() as f32, rect.height() as f32);
                } else if phase == Phase::Folding {
                    mgr.cards[idx].phase = Phase::Hidden;
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_CELEBRATE);
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                    to_destroy = mgr.remove_hidden_hwnds();
                }
                true
            }
            WM_TIMER if wp.0 == TIMER_CELEBRATE && mgr.cards[idx].phase == Phase::Trophy => {
                if unsafe { GetTickCount64() }.saturating_sub(mgr.cards[idx].celebrate_start_ms) >= CELEBRATE_MS {
                    mgr.cards[idx].begin_fold_into_pill();
                    to_destroy = mgr.remove_hidden_hwnds();
                } else {
                    let op = mgr.layout.clamped_opacity();
                    mgr.cards[idx].redraw(0, 1, op);
                }
                true
            }
            _ => false,
        }
    });
    destroy_all(to_destroy);
    if handled {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }
}
