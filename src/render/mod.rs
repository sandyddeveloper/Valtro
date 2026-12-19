//! Render subsystem: graphics device, compositor island visuals, image decoding, and glass policy.

pub mod device;
pub mod image;
pub mod island;
pub mod picture;
pub mod shoulder;
pub mod snow;

use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

use crate::config::Rgba;

const GLASS_NO_BLUR_ALPHA: u8 = 0xAC;
const MUSIC_MIX: f32 = 0.45;

/// Encapsulates glass translucency and album-art tint mixing policies.
pub struct GlassPolicy;

impl GlassPolicy {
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

pub fn transparency_enabled() -> bool { GlassPolicy::transparency_enabled() }
pub fn glass_tint(tint: Rgba, as_is: bool) -> Rgba { GlassPolicy::glass_tint(tint, as_is) }
pub fn music_tint(base: Rgba, music: Rgba) -> Rgba { GlassPolicy::music_tint(base, music) }

#[cfg(test)]
mod tests {
    use super::*;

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
