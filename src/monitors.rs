//! Monitor enumeration, DPI scale detection, and fullscreen app detection.

use windows::Win32::Foundation::{LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL, MONITORINFO, MONITORINFOEXW, MonitorFromPoint, MonitorFromRect,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, MONITORINFOF_PRIMARY};
use windows::core::BOOL;

use crate::config::FollowMode;
use crate::layout::RectI;

/// Describes one connected display monitor.
#[derive(Clone, Debug, PartialEq)]
pub struct MonitorInfo {
    pub id: String,
    pub rect: RectI,
    pub scale: f32,
    pub primary: bool,
}

const NEVER_FULLSCREEN: [&str; 4] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Windows.UI.Core.CoreWindow",
];

/// Encapsulates monitor enumeration, selection policy, and fullscreen state queries.
pub struct MonitorManager;

impl MonitorManager {
    /// Enumerates all connected display monitors with DPI scaling factors.
    pub fn enumerate() -> Vec<MonitorInfo> {
        unsafe extern "system" fn collect(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
            let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
            list.push(h);
            BOOL(1)
        }
        let mut handles: Vec<HMONITOR> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut handles as *mut _ as isize));
        }
        handles.into_iter().filter_map(Self::info_for).collect()
    }

    /// Queries the current work area (excluding docked taskbars/appbars) for `screen`.
    pub fn work_area(screen: RectI) -> Option<RectI> {
        let rect = RECT { left: screen.left, top: screen.top, right: screen.right, bottom: screen.bottom };
        unsafe {
            let h = MonitorFromRect(&rect, MONITOR_DEFAULTTONULL);
            if h.is_invalid() {
                return None;
            }
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(h, &mut mi).as_bool() {
                return None;
            }
            let w = mi.rcWork;
            Some(RectI { left: w.left, top: w.top, right: w.right, bottom: w.bottom })
        }
    }

    /// Resolves monitor metadata for an `HMONITOR`.
    pub fn info_for(h: HMONITOR) -> Option<MonitorInfo> {
        unsafe {
            let mut mi = MONITORINFOEXW::default();
            mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if !GetMonitorInfoW(h, &mut mi as *mut _ as *mut _).as_bool() {
                return None;
            }
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let r = mi.monitorInfo.rcMonitor;
            let name_len = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(mi.szDevice.len());
            Some(MonitorInfo {
                id: String::from_utf16_lossy(&mi.szDevice[..name_len]),
                rect: RectI { left: r.left, top: r.top, right: r.right, bottom: r.bottom },
                scale: dx as f32 / 96.0,
                primary: mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            })
        }
    }

    /// Picks the target monitor according to `mode`, falling back to primary or first.
    pub fn pick<'a>(
        mode: FollowMode,
        fixed: Option<&str>,
        cursor_monitor: Option<&str>,
        monitors: &'a [MonitorInfo],
    ) -> Option<&'a MonitorInfo> {
        let by_id = |id: Option<&str>| id.and_then(|id| monitors.iter().find(|m| m.id == id));
        let preferred = match mode {
            FollowMode::Follow => by_id(cursor_monitor),
            FollowMode::Fixed => by_id(fixed),
            FollowMode::Primary => None,
        };
        preferred
            .or_else(|| monitors.iter().find(|m| m.primary))
            .or_else(|| monitors.first())
    }

    /// Returns the monitor currently containing the mouse cursor.
    pub fn cursor_monitor() -> Option<MonitorInfo> {
        unsafe {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt).ok()?;
            Self::info_for(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST))
        }
    }
}

pub fn enumerate() -> Vec<MonitorInfo> { MonitorManager::enumerate() }
pub fn work_area(screen: RectI) -> Option<RectI> { MonitorManager::work_area(screen) }
pub fn info_for(h: HMONITOR) -> Option<MonitorInfo> { MonitorManager::info_for(h) }
pub fn pick_monitor<'a>(mode: FollowMode, fixed: Option<&str>, cursor_monitor: Option<&str>, monitors: &'a [MonitorInfo]) -> Option<&'a MonitorInfo> {
    MonitorManager::pick(mode, fixed, cursor_monitor, monitors)
}
pub fn cursor_monitor() -> Option<MonitorInfo> { MonitorManager::cursor_monitor() }

pub fn is_desktop(class_name: &str) -> bool {
    matches!(class_name, "Progman" | "WorkerW")
}

pub fn is_fullscreen(window: RectI, monitor: RectI, class_name: &str) -> bool {
    if NEVER_FULLSCREEN.contains(&class_name) {
        return false;
    }
    window.left <= monitor.left + 2 && window.top <= monitor.top + 2 && window.right >= monitor.right - 2 && window.bottom >= monitor.bottom - 2
}

pub fn game_holds_screen() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mons() -> Vec<MonitorInfo> {
        vec![
            MonitorInfo { id: r"\.\DISPLAY1".into(), rect: RectI { left: 0, top: 0, right: 1920, bottom: 1080 }, scale: 1.0, primary: true },
            MonitorInfo { id: r"\.\DISPLAY2".into(), rect: RectI { left: 1920, top: 0, right: 4480, bottom: 1440 }, scale: 1.25, primary: false },
        ]
    }

    #[test]
    fn pick_monitor_falls_back_to_primary_when_fixed_missing() {
        assert_eq!(pick_monitor(FollowMode::Fixed, Some(r"\.\DISPLAY9"), None, &mons()).unwrap().id, r"\.\DISPLAY1");
    }

    #[test]
    fn pick_monitor_fixed_uses_named_monitor() {
        assert_eq!(pick_monitor(FollowMode::Fixed, Some(r"\.\DISPLAY2"), None, &mons()).unwrap().id, r"\.\DISPLAY2");
    }

    #[test]
    fn pick_monitor_follow_uses_cursor_monitor() {
        assert_eq!(pick_monitor(FollowMode::Follow, None, Some(r"\.\DISPLAY2"), &mons()).unwrap().id, r"\.\DISPLAY2");
    }

    #[test]
    fn pick_monitor_primary_ignores_cursor() {
        assert_eq!(pick_monitor(FollowMode::Primary, None, Some(r"\.\DISPLAY2"), &mons()).unwrap().id, r"\.\DISPLAY1");
    }

    #[test]
    fn pick_monitor_without_primary_uses_first() {
        let mut m = mons();
        m[0].primary = false;
        assert_eq!(pick_monitor(FollowMode::Primary, None, None, &m).unwrap().id, r"\.\DISPLAY1");
    }

    #[test]
    fn pick_monitor_empty_is_none() {
        assert!(pick_monitor(FollowMode::Follow, None, Some("x"), &[]).is_none());
    }

    #[test]
    fn fullscreen_requires_full_cover_and_ignores_desktop() {
        let m = RectI { left: 0, top: 0, right: 1920, bottom: 1080 };
        assert!(is_fullscreen(m, m, "Chrome_WidgetWin_1"));
        assert!(!is_fullscreen(m, m, "WorkerW"));
        assert!(!is_fullscreen(m, m, "Progman"));
        assert!(!is_fullscreen(RectI { bottom: 1040, ..m }, m, "Chrome_WidgetWin_1"));
        let bigger = RectI { left: -8, top: -8, right: 1928, bottom: 1088 };
        assert!(is_fullscreen(bigger, m, "UnrealWindow"));
    }
}
