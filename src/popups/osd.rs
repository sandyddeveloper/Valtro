//! Suppresses Windows' built-in volume/brightness OSD while the island shows a level popup.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_SHOW, FindWindowExW, FindWindowW, GetClassNameW, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, OBJID_WINDOW, SW_HIDE, SWP_ASYNCWINDOWPOS,
    SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    ShowWindowAsync, WINEVENT_OUTOFCONTEXT,
};
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("XamlExplorerHostIslandWindow");
const MAX_W: i32 = 420;
const MAX_H: i32 = 130;

static UNTIL: AtomicU64 = AtomicU64::new(0);
static ALWAYS: AtomicBool = AtomicBool::new(false);

thread_local! {
    static HOOK: Cell<Option<HWINEVENTHOOK>> = const { Cell::new(None) };
}

/// Encapsulates Explorer OSD window hiding while level popups are active.
pub struct OsdSuppressor;

impl OsdSuppressor {
    pub fn is_popup_size(w: i32, h: i32, dpi: u32) -> bool {
        let dip = |v: i32| v * 96 / dpi.max(96) as i32;
        w > 0 && h > 0 && dip(w) <= MAX_W && dip(h) <= MAX_H
    }

    pub fn watch() {
        Self::stop();
        let pid = shell_process();
        if pid == 0 {
            return;
        }
        let hook = unsafe { SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_show), pid, 0, WINEVENT_OUTOFCONTEXT) };
        HOOK.set((!hook.is_invalid()).then_some(hook));
    }

    pub fn stop() {
        if let Some(h) = HOOK.take() {
            unsafe { let _ = UnhookWinEvent(h); }
        }
    }

    pub fn set_always_suppress(on: bool) {
        ALWAYS.store(on, Ordering::Relaxed);
    }

    pub fn keep_away(ms: u64) {
        UNTIL.store(unsafe { GetTickCount64() } + ms, Ordering::Relaxed);
        let pid = shell_process();
        let mut at = None;
        for _ in 0..64 {
            let Ok(h) = (unsafe { FindWindowExW(None, at, CLASS, None) }) else { break };
            hide_if_popup(h, pid);
            at = Some(h);
        }
    }
}

pub fn watch() { OsdSuppressor::watch(); }
pub fn stop() { OsdSuppressor::stop(); }
pub fn set_always_suppress(on: bool) { OsdSuppressor::set_always_suppress(on); }
pub fn keep_away(ms: u64) { OsdSuppressor::keep_away(ms); }

fn shell_process() -> u32 {
    let mut pid = 0;
    unsafe {
        if let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), None) {
            GetWindowThreadProcessId(tray, Some(&mut pid));
        }
    }
    pid
}

fn hide_if_popup(h: HWND, pid: u32) {
    let (mut r, mut owner) = (RECT::default(), 0);
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut owner));
        if owner != pid || !IsWindowVisible(h).as_bool() || GetWindowRect(h, &mut r).is_err() {
            return;
        }
        if OsdSuppressor::is_popup_size(r.right - r.left, r.bottom - r.top, GetDpiForWindow(h)) {
            let _ = ShowWindowAsync(h, SW_HIDE);
            let _ = SetWindowPos(
                h,
                None,
                0,
                0,
                0,
                0,
                SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
        }
    }
}

unsafe extern "system" fn on_show(_hook: HWINEVENTHOOK, _event: u32, hwnd: HWND, object: i32, child: i32, _thread: u32, _time: u32) {
    if object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    if !ALWAYS.load(Ordering::Relaxed) && unsafe { GetTickCount64() } >= UNTIL.load(Ordering::Relaxed) {
        return;
    }
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    if buf[..n.min(buf.len())] == *unsafe { CLASS.as_wide() } {
        hide_if_popup(hwnd, shell_process());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_small_popup_is_hidden_never_alt_tab() {
        assert!(OsdSuppressor::is_popup_size(211, 76, 120));
        assert!(!OsdSuppressor::is_popup_size(1920, 1080, 120));
        assert!(!OsdSuppressor::is_popup_size(0, 0, 120));
        assert!(OsdSuppressor::is_popup_size(800, 240, 192) && !OsdSuppressor::is_popup_size(800, 300, 192));
    }
}
