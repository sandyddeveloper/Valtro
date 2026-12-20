//! Native window snapping presets with DWM invisible-border compensation.

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
    IsZoomed, SW_MAXIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow,
};
use windows::core::BOOL;

use super::tasks::counts_as_task;
use super::winwatch::{facts, title_of};
use crate::i18n::tr;
use crate::layout::RectI;

/// Supported native window placement presets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SnapPreset {
    Left,
    Right,
    Center,
    Maximize,
    LeftThird,
    CenterThird,
    RightThird,
    LeftTwoThirds,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl SnapPreset {
    pub const ALL: [SnapPreset; 12] = [
        SnapPreset::Left,
        SnapPreset::Right,
        SnapPreset::Center,
        SnapPreset::Maximize,
        SnapPreset::LeftThird,
        SnapPreset::CenterThird,
        SnapPreset::RightThird,
        SnapPreset::LeftTwoThirds,
        SnapPreset::TopLeft,
        SnapPreset::TopRight,
        SnapPreset::BottomLeft,
        SnapPreset::BottomRight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SnapPreset::Left => tr("Left"),
            SnapPreset::Right => tr("Right"),
            SnapPreset::Center => tr("Center"),
            SnapPreset::Maximize => tr("Max"),
            SnapPreset::LeftThird => tr("Left 1/3"),
            SnapPreset::CenterThird => tr("Mid 1/3"),
            SnapPreset::RightThird => tr("Right 1/3"),
            SnapPreset::LeftTwoThirds => tr("Left 2/3"),
            SnapPreset::TopLeft => tr("Top L"),
            SnapPreset::TopRight => tr("Top R"),
            SnapPreset::BottomLeft => tr("Bot L"),
            SnapPreset::BottomRight => tr("Bot R"),
        }
    }

    /// Normalized `(x, y, w, h)` in `[0..1]` inside a miniature screen preview diagram.
    pub fn preview_rect(self) -> (f32, f32, f32, f32) {
        match self {
            SnapPreset::Left => (0.0, 0.0, 0.48, 1.0),
            SnapPreset::Right => (0.52, 0.0, 0.48, 1.0),
            SnapPreset::Center => (0.14, 0.10, 0.72, 0.80),
            SnapPreset::Maximize => (0.0, 0.0, 1.0, 1.0),
            SnapPreset::LeftThird => (0.0, 0.0, 0.31, 1.0),
            SnapPreset::CenterThird => (0.345, 0.0, 0.31, 1.0),
            SnapPreset::RightThird => (0.69, 0.0, 0.31, 1.0),
            SnapPreset::LeftTwoThirds => (0.0, 0.0, 0.65, 1.0),
            SnapPreset::TopLeft => (0.0, 0.0, 0.48, 0.47),
            SnapPreset::TopRight => (0.52, 0.0, 0.48, 0.47),
            SnapPreset::BottomLeft => (0.0, 0.53, 0.48, 0.47),
            SnapPreset::BottomRight => (0.52, 0.53, 0.48, 0.47),
        }
    }
}

/// Computes target screen-space rectangle inside `work` for `preset`.
pub fn snap_rect(work: RectI, preset: SnapPreset) -> RectI {
    let (l, t, r, b) = (work.left, work.top, work.right, work.bottom);
    let (w, h) = (work.width().max(1), work.height().max(1));
    let mid_x = l + w / 2;
    let mid_y = t + h / 2;
    let t1 = l + w / 3;
    let t2 = l + (w * 2) / 3;
    match preset {
        SnapPreset::Left => RectI { left: l, top: t, right: mid_x, bottom: b },
        SnapPreset::Right => RectI { left: mid_x, top: t, right: r, bottom: b },
        SnapPreset::Center => {
            let cw = (w * 74) / 100;
            let ch = (h * 84) / 100;
            let cl = l + (w - cw) / 2;
            let ct = t + (h - ch) / 2;
            RectI { left: cl, top: ct, right: cl + cw, bottom: ct + ch }
        }
        SnapPreset::Maximize => work,
        SnapPreset::LeftThird => RectI { left: l, top: t, right: t1, bottom: b },
        SnapPreset::CenterThird => RectI { left: t1, top: t, right: t2, bottom: b },
        SnapPreset::RightThird => RectI { left: t2, top: t, right: r, bottom: b },
        SnapPreset::LeftTwoThirds => RectI { left: l, top: t, right: t2, bottom: b },
        SnapPreset::TopLeft => RectI { left: l, top: t, right: mid_x, bottom: mid_y },
        SnapPreset::TopRight => RectI { left: mid_x, top: t, right: r, bottom: mid_y },
        SnapPreset::BottomLeft => RectI { left: l, top: mid_y, right: mid_x, bottom: b },
        SnapPreset::BottomRight => RectI { left: mid_x, top: mid_y, right: r, bottom: b },
    }
}

fn eligible(hwnd: HWND, self_pid: u32) -> bool {
    let mut pid = 0u32;
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return false;
        }
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid != 0 && pid != self_pid && counts_as_task(&facts(hwnd))
}

/// Returns `(hwnd_raw, window_title)` for the topmost active non-Valtro application window.
pub fn target_window() -> Option<(isize, String)> {
    let self_pid = std::process::id();
    let fg = unsafe { GetForegroundWindow() };
    if eligible(fg, self_pid) {
        return Some((fg.0 as isize, title_of(fg)));
    }
    struct Pick {
        self_pid: u32,
        found: Option<isize>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> BOOL {
        let state = unsafe { &mut *(lp.0 as *mut Pick) };
        if eligible(hwnd, state.self_pid) {
            state.found = Some(hwnd.0 as isize);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut pick = Pick { self_pid, found: None };
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut pick as *mut _ as isize)); }
    pick.found.map(|raw| (raw, title_of(HWND(raw as *mut _))))
}

/// Moves/resizes `hwnd_raw` cleanly into `preset` respecting monitor work area and DWM shadows.
pub fn snap_window(hwnd_raw: isize, preset: SnapPreset) -> bool {
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        if preset == SnapPreset::Maximize {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
            let _ = SetForegroundWindow(hwnd);
            return true;
        }
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
            return false;
        }
        let w = mi.rcWork;
        let work = RectI { left: w.left, top: w.top, right: w.right, bottom: w.bottom };
        let want = snap_rect(work, preset);
        if IsZoomed(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let mut win_r = RECT::default();
        let mut ext_r = RECT::default();
        let (dl, dt, dr, db) = if GetWindowRect(hwnd, &mut win_r).is_ok()
            && DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut ext_r as *mut RECT).cast(), size_of::<RECT>() as u32).is_ok()
        {
            (ext_r.left - win_r.left, ext_r.top - win_r.top, win_r.right - ext_r.right, win_r.bottom - ext_r.bottom)
        } else {
            (0, 0, 0, 0)
        };
        let x = want.left - dl;
        let y = want.top - dt;
        let cx = (want.width() + dl + dr).max(120);
        let cy = (want.height() + dt + db).max(80);
        let ok = SetWindowPos(hwnd, None, x, y, cx, cy, SWP_NOZORDER | SWP_NOACTIVATE).is_ok();
        if ok {
            let _ = SetForegroundWindow(hwnd);
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_rect_divides_halves_thirds_quadrants_and_center_inside_work_area() {
        let work = RectI { left: 100, top: 40, right: 1900, bottom: 1040 };
        let l = snap_rect(work, SnapPreset::Left);
        let r = snap_rect(work, SnapPreset::Right);
        assert_eq!((l.left, l.right, r.left, r.right), (100, 1000, 1000, 1900));

        let t1 = snap_rect(work, SnapPreset::LeftThird);
        let t2 = snap_rect(work, SnapPreset::CenterThird);
        let t3 = snap_rect(work, SnapPreset::RightThird);
        assert_eq!((t1.right, t2.left, t2.right, t3.left), (700, 700, 1300, 1300));

        let tl = snap_rect(work, SnapPreset::TopLeft);
        let br = snap_rect(work, SnapPreset::BottomRight);
        assert_eq!((tl.bottom, br.top), (540, 540));

        let c = snap_rect(work, SnapPreset::Center);
        assert!(c.left > work.left && c.right < work.right && c.top > work.top && c.bottom < work.bottom);
        assert_eq!(snap_rect(work, SnapPreset::Maximize), work);
    }
}
