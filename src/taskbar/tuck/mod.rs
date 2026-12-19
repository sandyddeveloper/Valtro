//! Carries out the docks' hiding (see `hide`): reads the windows on each
//! screen, slides docks in and out, and watches the pointer while one is
//! out over a window.

mod host;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GWL_STYLE, GetCursorPos, GetForegroundWindow, GetSystemMetrics,
    GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowArranged,
    IsWindowVisible, IsZoomed, SM_CXSCREEN, SM_CYSCREEN, WS_CAPTION, WS_POPUP, WS_THICKFRAME,
};
use windows::core::{BOOL, w};

use super::hide::Seen;
use super::winwatch;
use crate::config::BarWidth;
use crate::layout::RectI;
use crate::monitors;

/// The pointer has rested against a tucked dock's edge.
pub(super) const TIMER_EDGE: usize = 3;
/// Looks whether the pointer has left a dock that is out over a window.
pub(super) const TIMER_AWAY: usize = 4;
/// How long the pointer must push before the dock comes (a pointer only
/// passing along the edge doesn't call it).
pub(super) const EDGE_MS: u32 = 120;
pub(super) const AWAY_MS: u32 = 250;

/// How near a dock a menu may end and still be one opened from it (px).
const MENU_REACH: i32 = 8;

/// The desktop (there are small helper windows of its class too).
fn is_whole_desktop(hwnd: HWND) -> bool {
    let mut r = RECT::default();
    unsafe {
        IsWindowVisible(hwnd).as_bool()
            && monitors::is_desktop(&winwatch::class_of(hwnd))
            && GetWindowRect(hwnd, &mut r).is_ok()
            && r.right - r.left >= GetSystemMetrics(SM_CXSCREEN)
            && r.bottom - r.top >= GetSystemMetrics(SM_CYSCREEN)
    }
}

/// Whether `menu` lies on `dock` or against its edge.
pub(super) fn touches(dock: RectI, menu: RectI) -> bool {
    menu.left < dock.right + MENU_REACH && menu.right > dock.left - MENU_REACH && menu.top < dock.bottom + MENU_REACH && menu.bottom > dock.top - MENU_REACH
}

/// Small enough to be a menu: no wider than half `screen`, no taller than
/// three quarters (a borderless game or video is neither).
pub(super) fn menu_sized(r: RectI, screen: RectI) -> bool {
    (r.right - r.left) * 2 <= screen.right - screen.left && (r.bottom - r.top) * 4 <= (screen.bottom - screen.top) * 3
}

pub(super) fn rect_of(hwnd: HWND) -> Option<RectI> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r) }.ok()?;
    Some(RectI { left: r.left, top: r.top, right: r.right, bottom: r.bottom })
}

/// A menu is open on or against the dock at `dock` (#53): one of Windows'
/// own menus, or another app's own small popup in front (many tray icons
/// draw their menus themselves). Windows' taskbar stays while one is.
pub(super) fn menu_against(dock: RectI, screen: RectI) -> bool {
    let near = |h: HWND| unsafe { IsWindowVisible(h) }.as_bool() && rect_of(h).is_some_and(|r| touches(dock, r) && menu_sized(r, screen));
    let mut after = None;
    while let Ok(m) = unsafe { FindWindowExW(None, after, w!("#32768"), None) } {
        if near(m) {
            return true;
        }
        after = Some(m);
    }
    let front = unsafe { GetForegroundWindow() };
    if front.is_invalid() {
        return false;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(front, Some(&mut pid)) };
    let style = unsafe { GetWindowLongW(front, GWL_STYLE) } as u32;
    let popup = style & WS_POPUP.0 != 0 && style & WS_CAPTION.0 != WS_CAPTION.0;
    pid != unsafe { GetCurrentProcessId() } && popup && near(front)
}

pub(super) fn pointer_in(r: RectI) -> bool {
    let mut p = POINT::default();
    let ok = unsafe { GetCursorPos(&mut p) }.is_ok();
    ok && p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

/// `wanted` windows that are on screen and the desktop, the front one first.
pub(super) fn in_front_order(wanted: &HashSet<isize>) -> Vec<HWND> {
    struct Walk<'a>(&'a HashSet<isize>, Vec<HWND>);
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        // SAFETY: lp is the &mut Walk passed below, alive for the call.
        let walk = unsafe { &mut *(lp.0 as *mut Walk) };
        let on_screen = if walk.0.contains(&(hwnd.0 as isize)) { !unsafe { IsIconic(hwnd) }.as_bool() } else { is_whole_desktop(hwnd) };
        if on_screen {
            walk.1.push(hwnd);
        }
        BOOL(1)
    }
    let mut walk = Walk(wanted, Vec::new());
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut walk as *mut Walk as isize));
    }
    walk.1
}

/// Whether a dock runs along its screen's whole edge (#21): always, never,
/// or while a window on that screen is maximised.
pub(super) fn wants_full(width: BarWidth, maximised_here: bool) -> bool {
    match width {
        BarWidth::Fit => false,
        BarWidth::Full => true,
        BarWidth::Maximized => maximised_here,
    }
}

/// Whether Start or Search is open in front on the screen `id`.
pub(super) fn panel_here(id: &str) -> bool {
    winwatch::shell_panel_in_front().is_some()
        && winwatch::foreground().and_then(|h| see(HWND(h as *mut _))).is_some_and(|(on, _)| on == id)
}

/// A window and the screen it is on.
pub(super) fn see(hwnd: HWND) -> Option<(String, Seen)> {
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut r).ok()?;
        let screen = monitors::info_for(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST))?;
        let seen = Seen {
            rect: RectI { left: r.left, top: r.top, right: r.right, bottom: r.bottom },
            maximised: IsZoomed(hwnd).as_bool(),
            snapped: IsWindowArranged(hwnd).as_bool(),
            framed: GetWindowLongW(hwnd, GWL_STYLE) as u32 & (WS_THICKFRAME.0 | WS_CAPTION.0) != 0,
            class: winwatch::class_of(hwnd),
        };
        Some((screen.id, seen))
    }
}
