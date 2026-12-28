//! Windows accessibility integration: High Contrast detection & system-palette
//! theme, plus lightweight Win32 / UI Automation screen-reader announcements
//! via `SetWindowTextW` + `NotifyWinEvent` (zero extra crates).

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor,
};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW, NotifyWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EVENT_OBJECT_NAMECHANGE, OBJID_CLIENT, SPI_GETHIGHCONTRAST,
    SetWindowTextW, SystemParametersInfoW,
};
use windows::core::HSTRING;

use crate::config::{Backdrop, Rgba, Theme};

fn sys_rgba(idx: windows::Win32::Graphics::Gdi::SYS_COLOR_INDEX) -> Rgba {
    let c = unsafe { GetSysColor(idx) };
    Rgba((c & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, ((c >> 16) & 0xFF) as u8, 0xFF)
}

/// Returns true when Windows High Contrast mode is enabled.
pub fn is_high_contrast() -> bool {
    let mut hc = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some((&mut hc as *mut HIGHCONTRASTW).cast()),
            Default::default(),
        )
    };
    ok.is_ok() && (hc.dwFlags & HCF_HIGHCONTRASTON) != Default::default()
}

/// Builds a solid, maximum-legibility theme directly from active Windows High Contrast colors.
pub fn high_contrast_theme() -> Theme {
    Theme {
        backdrop: Backdrop::Solid,
        tint: sys_rgba(COLOR_WINDOW),
        text: sys_rgba(COLOR_WINDOWTEXT),
        subtext: sys_rgba(COLOR_GRAYTEXT),
        accent: sys_rgba(COLOR_HIGHLIGHT),
        chosen: true,
    }
}

/// Returns `high_contrast_theme()` when Windows High Contrast is active, else `base`.
pub fn effective_theme(base: &Theme) -> Theme {
    if is_high_contrast() { high_contrast_theme() } else { base.clone() }
}

/// Updates `hwnd`'s accessible name and notifies Narrator / NVDA / JAWS of the change.
pub fn announce(hwnd: HWND, text: &str) {
    if hwnd.0.is_null() {
        return;
    }
    let clean = text.trim();
    if clean.is_empty() {
        return;
    }
    unsafe {
        let _ = SetWindowTextW(hwnd, &HSTRING::from(clean));
        NotifyWinEvent(EVENT_OBJECT_NAMECHANGE, hwnd, OBJID_CLIENT.0, CHILDID_SELF as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_contrast_theme_is_always_solid_and_opaque() {
        let t = high_contrast_theme();
        assert_eq!(t.backdrop, Backdrop::Solid);
        assert_eq!(t.tint.3, 0xFF);
        assert_eq!(t.text.3, 0xFF);
        assert_eq!(t.accent.3, 0xFF);
    }
}
