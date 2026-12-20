//! Carries out the docks' hiding (see `hide`): reads the windows on each
//! screen, slides docks in and out, and watches the pointer while one is
//! out over a window.

mod host;
#[cfg(test)]
mod tests;

use std::collections::HashSet;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GetCursorPos, GetForegroundWindow,
    GetSystemMetrics, GetWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, HWND_TOPMOST,
    IsIconic, IsWindowArranged, IsWindowVisible, IsZoomed, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, WS_CAPTION, WS_EX_TOPMOST, WS_POPUP, WS_THICKFRAME,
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
/// Looks whether an external topmost window covered an open dock or edge handle.
pub(super) const TIMER_TOPMOST: usize = 19;
/// How long the pointer must push before the dock comes (a pointer only
/// passing along the edge doesn't call it).
pub(super) const EDGE_MS: u32 = 120;
pub(super) const AWAY_MS: u32 = 250;
pub(super) const TOPMOST_MS: u32 = 150;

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

/// Whether `other` meaningfully intersects `bar` (ignoring tiny 0x0/1x1 helper windows).
pub(super) fn overlaps_cover(bar: RectI, other: RectI) -> bool {
    other.right - other.left > 4
        && other.bottom - other.top > 4
        && other.left < bar.right
        && other.right > bar.left
        && other.top < bar.bottom
        && other.bottom > bar.top
}

/// Windows and system overlays the dock must never cover when re-raising itself.
pub(super) fn is_protected_overlay(class: &str, exe_name: Option<&str>, popup_menu: bool) -> bool {
    if popup_menu || monitors::is_desktop(class) {
        return true;
    }
    if matches!(class, "#32768" | "tooltips_class32" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
        || class.starts_with("XamlExplorerHostIslandWindow")
    {
        return true;
    }
    exe_name.is_some_and(|name| {
        matches!(
            name.to_ascii_lowercase().as_str(),
            "startmenuexperiencehost.exe" | "searchhost.exe" | "shellexperiencehost.exe" | "lockapp.exe"
        )
    })
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let ok = unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), size_of::<u32>() as u32) };
    ok.is_ok() && cloaked != 0
}

fn exe_file_name(pid: u32) -> Option<String> {
    crate::task_manager::sys::exe_path(pid).and_then(|p| p.rsplit(['\\', '/']).next().map(str::to_owned))
}

/// Highest external visible window currently above `target` in z-order that
/// overlaps `target_rect` (ignoring system panels, menus, and Valtro's own windows).
pub(crate) fn highest_covering_window(target: HWND, target_rect: RectI, screen: RectI) -> Option<HWND> {
    let me = unsafe { GetCurrentProcessId() };
    let mut highest = None;
    let mut cur = target;
    while let Ok(prev) = unsafe { GetWindow(cur, GW_HWNDPREV) } {
        if prev.is_invalid() || prev == cur {
            break;
        }
        cur = prev;
        if !unsafe { IsWindowVisible(cur).as_bool() } || unsafe { IsIconic(cur).as_bool() } || is_cloaked(cur) {
            continue;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(cur, Some(&mut pid)) };
        if pid == 0 || pid == me {
            continue;
        }
        let Some(r) = rect_of(cur) else { continue };
        if !overlaps_cover(target_rect, r) {
            continue;
        }
        let class = winwatch::class_of(cur);
        let style = unsafe { GetWindowLongW(cur, GWL_STYLE) } as u32;
        let popup_menu = style & WS_POPUP.0 != 0 && style & WS_CAPTION.0 != WS_CAPTION.0 && menu_sized(r, screen);
        let exe_name = if matches!(class.as_str(), "Windows.UI.Core.CoreWindow" | "ApplicationFrameWindow") {
            exe_file_name(pid)
        } else {
            None
        };
        if !is_protected_overlay(&class, exe_name.as_deref(), popup_menu) {
            highest = Some(cur);
        }
    }
    highest
}

/// Whether the foreground window belongs to an external always-on-top app.
pub(crate) fn external_topmost_active() -> bool {
    let front = unsafe { GetForegroundWindow() };
    if front.is_invalid() {
        return false;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(front, Some(&mut pid)) };
    if pid == 0 || pid == unsafe { GetCurrentProcessId() } {
        return false;
    }
    let ex = unsafe { GetWindowLongW(front, GWL_EXSTYLE) } as u32;
    if ex & WS_EX_TOPMOST.0 == 0 {
        return false;
    }
    let class = winwatch::class_of(front);
    let exe_name = exe_file_name(pid);
    !is_protected_overlay(&class, exe_name.as_deref(), false)
}

/// Raises `hwnd` above the highest external covering window while keeping Valtro overlays/modals above it.
pub(crate) fn raise_hwnd_above_cover(hwnd: HWND, rect: RectI, screen: RectI) -> bool {
    let Some(blocker) = highest_covering_window(hwnd, rect, screen) else {
        return false;
    };
    unsafe {
        let self_top = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        let prev = GetWindow(blocker, GW_HWNDPREV).ok().filter(|p| !p.is_invalid() && *p != hwnd);
        let prev_top = prev.is_some_and(|p| GetWindowLongW(p, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0);
        let after = if self_top && prev_top { prev } else { Some(HWND_TOPMOST) };
        SetWindowPos(hwnd, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE).is_ok()
    }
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
