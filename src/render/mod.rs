//! Render subsystem: graphics device, compositor island visuals, image decoding, and glass policy.

pub mod device;
pub mod image;
pub mod island;
pub mod picture;
pub mod shoulder;
pub mod snow;

use std::sync::OnceLock;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{BOOL, w};

use crate::config::Rgba;

const GLASS_NO_BLUR_ALPHA: u8 = 0xAC;
const MUSIC_MIX: f32 = 0.45;
const WINDOWS_11_BUILD: u32 = 22_000;

/// Encapsulates glass translucency and album-art tint mixing policies across Windows 10 and 11.
pub struct GlassPolicy;

impl GlassPolicy {
    /// Parses a registry `CurrentBuildNumber` string into a numeric build number.
    pub fn parse_build(s: &str) -> u32 {
        s.trim().trim_end_matches('\0').parse::<u32>().unwrap_or(0)
    }

    /// Returns the cached Windows build number (`19041+` on Win10 2004+, `22000+` on Win11+).
    pub fn windows_build() -> u32 {
        static BUILD: OnceLock<u32> = OnceLock::new();
        *BUILD.get_or_init(|| {
            let mut buf = [0u16; 32];
            let mut bytes = size_of_val(&buf) as u32;
            let status = unsafe {
                RegGetValueW(
                    HKEY_LOCAL_MACHINE,
                    w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
                    w!("CurrentBuildNumber"),
                    RRF_RT_REG_SZ,
                    None,
                    Some(buf.as_mut_ptr().cast()),
                    Some(&mut bytes),
                )
            };
            if status.is_err() { return 0; }
            let n = (bytes as usize / 2).min(buf.len());
            Self::parse_build(&String::from_utf16_lossy(&buf[..n]))
        })
    }

    /// HostBackdrop DWM acrylic composition on unredirected popups requires Windows 11 (22000+).
    pub fn host_backdrop_supported() -> bool {
        Self::windows_build() >= WINDOWS_11_BUILD
    }

    /// Enables DWM host-backdrop blur on Windows 11+; no-op on Windows 10 so popups stay clean.
    pub fn enable_host_backdrop(hwnd: HWND) {
        if !Self::host_backdrop_supported() { return; }
        let on = BOOL(1);
        unsafe {
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), size_of::<BOOL>() as u32);
        }
    }

    /// Checks Windows' "Transparency effects" user setting.
    pub fn transparency_enabled() -> bool {
        let mut val = 1u32;
        let mut len = size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                w!("EnableTransparency"),
                RRF_RT_REG_DWORD,
                None,
                Some((&mut val as *mut u32).cast()),
                Some(&mut len),
            )
        };
        status.is_err() || val != 0
    }

    /// Deepens glass tint opacity when blur is disabled unless the user chose explicit opacity.
    pub fn glass_tint(tint: Rgba, chosen: bool) -> Rgba {
        if chosen {
            tint
        } else {
            Rgba(tint.0, tint.1, tint.2, tint.3.max(GLASS_NO_BLUR_ALPHA))
        }
    }

    /// Blends `base` toward the dominant `music` color while preserving `base`'s alpha.
    pub fn music_tint(base: Rgba, music: Rgba) -> Rgba {
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * MUSIC_MIX).round() as u8;
        Rgba(mix(base.0, music.0), mix(base.1, music.1), mix(base.2, music.2), base.3)
    }
}

pub fn host_backdrop_supported() -> bool { GlassPolicy::host_backdrop_supported() }
pub fn enable_host_backdrop(hwnd: HWND) { GlassPolicy::enable_host_backdrop(hwnd); }
pub fn transparency_enabled() -> bool { GlassPolicy::transparency_enabled() }
pub fn glass_tint(tint: Rgba, as_is: bool) -> Rgba { GlassPolicy::glass_tint(tint, as_is) }
pub fn music_tint(base: Rgba, music: Rgba) -> Rgba { GlassPolicy::music_tint(base, music) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_backdrop_distinguishes_windows_10_from_windows_11_builds() {
        assert!(GlassPolicy::parse_build("19045\0") < WINDOWS_11_BUILD);
        assert!(GlassPolicy::parse_build("19041") < WINDOWS_11_BUILD);
        assert!(GlassPolicy::parse_build("22000") >= WINDOWS_11_BUILD);
        assert!(GlassPolicy::parse_build("26100\0") >= WINDOWS_11_BUILD);
        assert_eq!(GlassPolicy::parse_build(""), 0);
    }

    #[test]
    fn music_leans_the_tint_towards_its_colour_and_keeps_the_glass() {
        let base = Rgba(0x10, 0x10, 0x10, 0x99);
        let red = Rgba(0xF0, 0x20, 0x20, 0xFF);
        let t = music_tint(base, red);
        assert_eq!(t.3, base.3);
        assert!(t.0 > base.0 && t.0 < red.0 && t.1 > base.1 && t.1 < red.1 && t.2 > base.2 && t.2 < red.2);
        assert!(t.0 > t.1 && t.0 > t.2);
        let w = music_tint(base, Rgba(0xFF, 0xFF, 0xFF, 0xFF));
        assert!(w.0 < 0xA0 && w.0 == w.1 && w.1 == w.2);
    }

    #[test]
    fn tint_gets_denser_without_blur() {
        let t = Rgba(0x1C, 0x1C, 0x1E, 0x99);
        assert_eq!(glass_tint(t, true), t);
        assert_eq!(glass_tint(t, false), Rgba(0x1C, 0x1C, 0x1E, GLASS_NO_BLUR_ALPHA));
        assert_eq!(glass_tint(Rgba(1, 2, 3, 0xFF), false).3, 0xFF);
    }
}
