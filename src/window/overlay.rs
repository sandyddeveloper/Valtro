//! Borderless topmost overlay window hosting the island composition surface.

use std::cell::Cell;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, SetWindowRgn};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, ENDSESSION_CLOSEAPP,
    GWL_EXSTYLE, GWLP_USERDATA, GetWindowLongPtrW, IDC_ARROW, LWA_ALPHA, LoadCursorW,
    MA_NOACTIVATE, PostQuitMessage, RegisterClassExW, SetLayeredWindowAttributes,
    SetWindowLongPtrW, WM_CLOSE, WM_DESTROY, WM_ENDSESSION, WM_MOUSEACTIVATE, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use crate::app::App;
use crate::events::{WM_APP_ANIM_DONE, WM_APP_EVENT, WM_APP_QUIT};

pub const CLASS_NAME: PCWSTR = w!("PixelPerchOverlay");

thread_local! {
    static BUSY: Cell<bool> = const { Cell::new(false) };
    static PENDING_DRAIN: Cell<bool> = const { Cell::new(false) };
    static PENDING_ANIMATIONS: Cell<usize> = const { Cell::new(0) };
    static PENDING_QUIT: Cell<bool> = const { Cell::new(false) };
}

/// Encapsulates Win32 overlay window creation, hit-region clipping, and message dispatch.
pub struct OverlayWindow;

impl OverlayWindow {
    pub fn create() -> Result<HWND> {
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CLASS_NAME,
                ..Default::default()
            };
            RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED,
                CLASS_NAME,
                w!("Valtro"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            let on = windows::core::BOOL(1);
            let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                hwnd,
                windows::Win32::Graphics::Dwm::DWMWA_USE_HOSTBACKDROPBRUSH,
                (&on as *const windows::core::BOOL).cast(),
                size_of::<windows::core::BOOL>() as u32,
            );
            Ok(hwnd)
        }
    }

    pub fn attach(hwnd: HWND, app: Box<App>) {
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(app) as isize);
        }
    }

    pub fn set_region(hwnd: HWND, rect: Option<crate::layout::RectI>) {
        unsafe {
            let region = rect.map(|r| CreateRectRgn(r.left, r.top, r.right, r.bottom));
            if region.is_some_and(|r| r.is_invalid()) || SetWindowRgn(hwnd, region, true) == 0 {
                if let Some(r) = region {
                    if !r.is_invalid() {
                        let _ = DeleteObject(r.into());
                    }
                    Self::set_click_through(hwnd, true);
                }
                crate::log::debug("island region failed");
            }
        }
    }

    pub fn set_click_through(hwnd: HWND, on: bool) {
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let t = WS_EX_TRANSPARENT.0 as isize;
            let new = if on { ex | t } else { ex & !t };
            if new != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new);
            }
        }
    }
}

pub fn create() -> Result<HWND> { OverlayWindow::create() }
pub fn attach(hwnd: HWND, app: Box<App>) { OverlayWindow::attach(hwnd, app) }
pub fn set_region(hwnd: HWND, rect: Option<crate::layout::RectI>) { OverlayWindow::set_region(hwnd, rect) }
pub fn set_click_through(hwnd: HWND, on: bool) { OverlayWindow::set_click_through(hwnd, on) }

fn is_being_closed(msg: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    msg == WM_ENDSESSION && wparam.0 != 0 && lparam.0 as u32 & ENDSESSION_CLOSEAPP != 0
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let app = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
        if msg == WM_DESTROY {
            crate::taskbar::appbar::remove(hwnd);
            if !app.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(app));
            }
            PostQuitMessage(0);
            return LRESULT(0);
        }
        if msg == WM_MOUSEACTIVATE {
            return LRESULT(MA_NOACTIVATE as isize);
        }
        if msg == WM_APP_QUIT || is_being_closed(msg, wparam, lparam) {
            if BUSY.get() {
                PENDING_QUIT.set(true);
            } else {
                let _ = DestroyWindow(hwnd);
            }
            return LRESULT(0);
        }
        if !app.is_null() {
            if BUSY.get() {
                if msg == WM_APP_ANIM_DONE {
                    PENDING_ANIMATIONS.set(PENDING_ANIMATIONS.get() + 1);
                    return LRESULT(0);
                }
                if msg == WM_APP_EVENT {
                    PENDING_DRAIN.set(true);
                    return LRESULT(0);
                }
            } else {
                BUSY.set(true);
                let handled = (*app).handle_message(msg, wparam, lparam);
                while PENDING_DRAIN.get() || PENDING_ANIMATIONS.get() != 0 {
                    if PENDING_DRAIN.replace(false) {
                        (*app).handle_message(WM_APP_EVENT, WPARAM(0), LPARAM(0));
                    }
                    for _ in 0..PENDING_ANIMATIONS.replace(0) {
                        (*app).handle_message(WM_APP_ANIM_DONE, WPARAM(0), LPARAM(0));
                    }
                }
                BUSY.set(false);
                if PENDING_QUIT.replace(false) {
                    let _ = DestroyWindow(hwnd);
                    return handled.unwrap_or_default();
                }
                if let Some(r) = handled {
                    return r;
                }
            }
        }
        if msg == WM_CLOSE {
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_uninstall_closes_the_app_but_signing_out_does_not() {
        let closed = |msg, w, l| is_being_closed(msg, WPARAM(w), LPARAM(l));
        assert!(closed(WM_ENDSESSION, 1, 1));
        assert!(!closed(WM_ENDSESSION, 1, 0x8000_0000));
        assert!(!closed(WM_ENDSESSION, 0, 1));
        assert!(!closed(WM_CLOSE, 1, 1));
    }
}
