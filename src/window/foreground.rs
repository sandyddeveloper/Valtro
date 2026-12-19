//! WinEvent hooks monitoring foreground, minimize, and window location transitions.

#[cfg(test)]
#[path = "foreground_tests.rs"]
mod tests;

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromRect, MonitorFromWindow};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MINIMIZESTART, EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow,
    GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowArranged,
    IsWindowVisible, IsZoomed, OBJID_WINDOW, PostMessageW, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WS_CAPTION, WS_EX_TOPMOST, WS_THICKFRAME,
};
use windows::core::BOOL;

use crate::events::WM_APP_FOREGROUND;
use crate::layout::RectI;
use crate::monitors::{is_desktop, is_fullscreen};
use crate::taskbar::tasks::counts_as_task;
use crate::taskbar::winwatch::{class_of, facts};

thread_local! {
    static TARGET: Cell<isize> = const { Cell::new(0) };
    static FG_HOOK: Cell<isize> = const { Cell::new(0) };
    static MIN_HOOK: Cell<isize> = const { Cell::new(0) };
    static LOC_HOOK: Cell<isize> = const { Cell::new(0) };
    static LOC_PID: Cell<u32> = const { Cell::new(0) };
}

/// Snapshot of a visible non-minimized window on a monitor.
#[derive(Clone, Debug, PartialEq)]
pub struct AppWindow {
    pub rect: RectI,
    pub class: String,
    pub zoomed: bool,
    pub framed: bool,
    pub topmost: bool,
    pub snapped: bool,
}

const SNAP_TOP_SLACK: i32 = 16;
const ISLAND_BAND: i32 = 40;

fn snapped_under_island(w: &AppWindow, screen: RectI) -> bool {
    let mid = (screen.left + screen.right) / 2;
    w.snapped
        && w.rect.top <= screen.top + SNAP_TOP_SLACK
        && w.rect.left < mid + ISLAND_BAND
        && w.rect.right > mid - ISLAND_BAND
}

/// Computes `(fullscreen, maximized)` for `screen` from z-ordered `windows`.
pub fn screen_state(windows: &[AppWindow], screen: RectI) -> (bool, bool) {
    let fills = |w: &AppWindow| is_fullscreen(w.rect, screen, &w.class) && (!w.zoomed || (!w.framed && w.rect == screen));
    let windows = windows.split(|w| is_desktop(&w.class)).next().unwrap_or_default();
    let front = windows.iter().find(|w| !w.topmost || fills(w));
    (
        front.is_some_and(fills),
        windows.iter().any(|w| w.zoomed || fills(w) || snapped_under_island(w, screen)),
    )
}

/// Enumerates relevant app windows covering or positioned on `screen`.
pub fn app_windows(screen: RectI) -> Vec<AppWindow> {
    struct Walk {
        monitor: HMONITOR,
        screen: RectI,
        found: Vec<AppWindow>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let walk = unsafe { &mut *(lp.0 as *mut Walk) };
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return BOOL(1);
            }
            if MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) != walk.monitor && !is_desktop(&class_of(hwnd)) {
                return BOOL(1);
            }
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r).is_err() {
                return BOOL(1);
            }
            let rect = RectI { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
            let zoomed = IsZoomed(hwnd).as_bool();
            let snapped = !zoomed && IsWindowArranged(hwnd).as_bool();
            if walk.found.iter().any(|w| !w.topmost) && !zoomed && !snapped && !is_fullscreen(rect, walk.screen, "") {
                return BOOL(1);
            }
            let f = facts(hwnd);
            let desktop = is_desktop(&f.class) && is_fullscreen(rect, walk.screen, "");
            if desktop || counts_as_task(&f) {
                let framed = GetWindowLongW(hwnd, GWL_STYLE) as u32 & (WS_THICKFRAME.0 | WS_CAPTION.0) != 0;
                let topmost = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
                walk.found.push(AppWindow { rect, class: f.class, zoomed, framed, topmost, snapped });
            }
        }
        BOOL(1)
    }
    let r = RECT { left: screen.left, top: screen.top, right: screen.right, bottom: screen.bottom };
    let mut walk = Walk { monitor: unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST) }, screen, found: Vec::new() };
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut walk as *mut Walk as isize)); }
    walk.found
}

fn post() {
    let h = TARGET.with(|t| t.get());
    if h != 0 {
        unsafe { let _ = PostMessageW(Some(HWND(h as *mut _)), WM_APP_FOREGROUND, WPARAM(0), LPARAM(0)); }
    }
}

fn rehook_location() {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        if pid == LOC_PID.with(|p| p.get()) && LOC_HOOK.with(|h| h.get()) != 0 {
            return;
        }
        let old = LOC_HOOK.with(|h| h.replace(0));
        if old != 0 {
            let _ = UnhookWinEvent(HWINEVENTHOOK(old as *mut _));
        }
        LOC_PID.with(|p| p.set(pid));
        if pid == 0 {
            return;
        }
        let h = SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            None,
            Some(on_event),
            pid,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        LOC_HOOK.with(|c| c.set(h.0 as isize));
    }
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        rehook_location();
        post();
        return;
    }
    if event == EVENT_SYSTEM_MINIMIZESTART || event == EVENT_SYSTEM_MINIMIZEEND {
        post();
        return;
    }
    if id_object == OBJID_WINDOW.0 && id_child == 0 && hwnd == unsafe { GetForegroundWindow() } {
        post();
    }
}

/// Encapsulates WinEvent hook subscription lifecycle.
pub struct ForegroundWatcher;

impl ForegroundWatcher {
    pub fn start(hwnd: HWND) {
        TARGET.with(|t| t.set(hwnd.0 as isize));
        if FG_HOOK.with(|h| h.get()) != 0 {
            return;
        }
        unsafe {
            let h = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
            FG_HOOK.with(|c| c.set(h.0 as isize));
            let h = SetWinEventHook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
            MIN_HOOK.with(|c| c.set(h.0 as isize));
        }
        rehook_location();
    }

    pub fn stop() {
        for hook in [&FG_HOOK, &MIN_HOOK, &LOC_HOOK] {
            let old = hook.with(|h| h.replace(0));
            if old != 0 {
                unsafe { let _ = UnhookWinEvent(HWINEVENTHOOK(old as *mut _)); }
            }
        }
        LOC_PID.with(|p| p.set(0));
    }
}

pub fn start(hwnd: HWND) { ForegroundWatcher::start(hwnd) }
pub fn stop() { ForegroundWatcher::stop() }
