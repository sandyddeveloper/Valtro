//! Win32 message loop & HWND creation for the Centered Desktop Notes Folder Modal.

use std::cell::RefCell;
use std::sync::Once;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, IDC_ARROW, KillTimer, LoadCursorW, RegisterClassExW,
    WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_TIMER, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use super::desktop_modal::{HOST, Phase, TIMER_EXT_WATCH, TIMER_FOLD_DONE};
use crate::config::Config;
use crate::events::{EventSender, WM_APP_ANIM_DONE};
use crate::layout::RectI;
use crate::monitors::MonitorInfo;
use crate::render::device::RenderDevice;

pub(super) type NotesEnv = (Config, RenderDevice, EventSender, MonitorInfo, RectI);

thread_local! {
    static ENV: RefCell<Option<NotesEnv>> = const { RefCell::new(None) };
}

pub(super) fn set_env(cfg: &Config, dev: &RenderDevice, tx: &EventSender, monitor: &MonitorInfo, pill: RectI) {
    ENV.with(|e| { *e.borrow_mut() = Some((cfg.clone(), dev.clone(), tx.clone(), monitor.clone(), pill)); });
}

pub(super) fn get_env() -> Option<NotesEnv> { ENV.with(|e| e.borrow().clone()) }
pub(super) fn clear_env() { ENV.with(|e| { *e.borrow_mut() = None; }); }

pub(super) fn destroy_if_hidden() {
    let hwnd = HOST.with(|cell| {
        let mut b = cell.borrow_mut();
        if b.as_ref().is_some_and(|h| h.phase == Phase::Hidden) { b.take().map(|h| h.hwnd) } else { None }
    });
    if let Some(hwnd) = hwnd { unsafe { let _ = DestroyWindow(hwnd); } }
}

const CLASS: PCWSTR = w!("ValtroNotesModal");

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
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
            CLASS, PCWSTR::null(), WS_POPUP, 0, 0, 1, 1, None, None, Some(inst.into()), None,
        )?;
        crate::render::enable_host_backdrop(hwnd);
        Ok(hwnd)
    }
}

pub(super) unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = HOST.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() && let Some(h) = b.as_mut() && h.hwnd == hwnd {
            match msg {
                WM_LBUTTONDOWN => { h.on_pointer_down(lp); return true; }
                WM_MOUSEMOVE => { h.on_pointer_move(lp); return true; }
                WM_LBUTTONUP => { h.on_pointer_up(lp); return true; }
                WM_CAPTURECHANGED => {
                    if let Some(d) = h.card_drag.take() && d.active { h.redraw(); }
                    return true;
                }
                WM_ACTIVATE if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE && h.phase == Phase::Open && unsafe { GetTickCount64() }.saturating_sub(h.opened_ms) > 120 => {
                    h.close_modal();
                    return true;
                }
                WM_TIMER if wp.0 == TIMER_EXT_WATCH && h.phase == Phase::Open && h.card_drag.is_none() => {
                    let mut pt = POINT::default();
                    let raw = unsafe { (GetAsyncKeyState(i32::from(VK_LBUTTON.0)) | GetAsyncKeyState(i32::from(VK_RBUTTON.0))) as u16 };
                    let held = (raw & 0x8000) != 0;
                    if (held || (raw & 0x0001) != 0) && !h.was_ext_down && unsafe { GetCursorPos(&mut pt) }.is_ok() && !h.modal_rect.contains(pt.x, pt.y) && unsafe { GetTickCount64() }.saturating_sub(h.opened_ms) > 80 {
                        h.was_ext_down = true;
                        h.close_modal();
                    } else {
                        h.was_ext_down = held;
                    }
                    return true;
                }
                WM_CHAR => {
                    let c = char::from_u32(wp.0 as u32).unwrap_or('\0');
                    if c == '\u{1b}' && !h.search.active() && !h.editor.keys.active() { h.close_modal(); return true; }
                    if h.search.active() { match c { '\u{1b}' => { h.search.text.clear(); h.search.release(); } c => h.search.type_char(c) } h.redraw(); return true; }
                    if h.editor.keys.active() { h.editor.on_char(c, hwnd); h.save_and_notify(); h.redraw(); return true; }
                }
                WM_KEYDOWN if h.editor.keys.active() => {
                    if h.editor.on_key(VIRTUAL_KEY(wp.0 as u16)) { h.save_and_notify(); h.redraw(); return true; }
                }
                WM_MOUSEWHEEL => {
                    let delta = (wp.0 >> 16) as i16 as f32;
                    if h.editing_id.is_some() { h.editor.on_wheel(delta as i32); } else { h.scroll = (h.scroll - delta / 120.0 * 36.0).clamp(0.0, (h.content_h - h.grid_rect.h).max(0.0)); }
                    h.redraw();
                    return true;
                }
                WM_APP_ANIM_DONE | WM_TIMER if msg == WM_APP_ANIM_DONE || wp.0 == TIMER_FOLD_DONE => {
                    unsafe { let _ = KillTimer(Some(hwnd), TIMER_FOLD_DONE); }
                    if h.phase == Phase::Opening {
                        h.phase = Phase::Open;
                        let _ = h.visual.reset_root_transform();
                        h.modal_rect = h.centered_rect();
                        h.sync_hwnd(h.modal_rect, h.modal_rect.width() as f32, h.modal_rect.height() as f32);
                    } else if h.phase == Phase::Closing {
                        h.finish_hide();
                    }
                    return true;
                }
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
