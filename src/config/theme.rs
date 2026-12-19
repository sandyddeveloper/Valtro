//! Theme definitions, built-in palette registry, and wallpaper-derived dynamic theme state.

use std::sync::Mutex;

use serde::Deserialize;

use super::types::{Backdrop, Rgba};

pub const ACCENT: Rgba = Rgba(0x2B, 0xE4, 0xEA, 0xFF);
pub const WHITE: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
pub const WHITE_DIM: Rgba = Rgba(0xFF, 0xFF, 0xFF, 0x99);
pub const INK: Rgba = Rgba(0x1C, 0x1C, 0x1E, 0xFF);
pub const INK_DIM: Rgba = Rgba(0x1C, 0x1C, 0x1E, 0x99);
pub const OPACITY_MIN: f32 = 20.0;
pub const WALLPAPER_THEME: &str = "wallpaper";

static FROM_WALLPAPER: Mutex<Option<Theme>> = Mutex::new(None);

/// Visual theme palette for both the island and glass dock.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub backdrop: Backdrop,
    pub tint: Rgba,
    pub text: Rgba,
    pub subtext: Rgba,
    pub accent: Rgba,
    #[serde(skip)]
    pub chosen: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            backdrop: Backdrop::Glass,
            tint: Rgba(0x1C, 0x1C, 0x1E, 0x80),
            text: WHITE,
            subtext: WHITE_DIM,
            accent: ACCENT,
            chosen: false,
        }
    }
}

impl Theme {
    /// Returns the tint opacity as a rounded percentage.
    pub fn opacity(&self) -> f32 {
        (f32::from(self.tint.3) / 2.55).round()
    }

    /// Derives a copy of this theme with explicit percentage opacity.
    pub fn with_opacity(&self, percent: f32) -> Theme {
        let alpha = (percent.clamp(OPACITY_MIN, 100.0) * 2.55).round() as u8;
        let backdrop = if alpha == 0xFF { Backdrop::Solid } else { Backdrop::Glass };
        Theme {
            backdrop,
            tint: Rgba(self.tint.0, self.tint.1, self.tint.2, alpha),
            chosen: true,
            ..self.clone()
        }
    }
}

/// Manages built-in color palettes and dynamic wallpaper theme updates.
pub struct ThemeRegistry;

impl ThemeRegistry {
    /// Updates the cached wallpaper-derived theme and returns true if it changed.
    pub fn set_wallpaper_theme(theme: Theme) -> bool {
        let mut kept = FROM_WALLPAPER.lock().unwrap_or_else(|e| e.into_inner());
        let changed = kept.as_ref() != Some(&theme);
        *kept = Some(theme);
        changed
    }

    /// Returns the cached wallpaper-derived theme or the default glass theme.
    pub fn wallpaper_theme() -> Theme {
        FROM_WALLPAPER
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or_default()
    }

    /// Returns all built-in themes in Settings display order.
    pub fn builtins() -> [(&'static str, Theme); 11] {
        let solid = |tint| Theme { backdrop: Backdrop::Solid, tint, ..Theme::default() };
        let glass = |(r, g, b), accent| Theme { tint: Rgba(r, g, b, 0xB8), accent, ..Theme::default() };
        [
            (WALLPAPER_THEME, Self::wallpaper_theme()),
            ("glass", Theme::default()),
            ("mono", Theme { tint: Rgba(0x1C, 0x1C, 0x1E, 0xB8), accent: Rgba(0xE5, 0xE5, 0xEA, 0xFF), ..Theme::default() }),
            ("black", solid(Rgba(0x00, 0x00, 0x00, 0xFF))),
            ("graphite", solid(Rgba(0x2B, 0x2B, 0x2E, 0xFF))),
            (
                "light",
                Theme {
                    backdrop: Backdrop::Glass,
                    tint: Rgba(0xF2, 0xF2, 0xF7, 0xB3),
                    text: INK,
                    subtext: INK_DIM,
                    accent: ACCENT,
                    chosen: false,
                },
            ),
            ("ocean", glass((0x0B, 0x25, 0x3B), Rgba(0x66, 0xCC, 0xFF, 0xFF))),
            ("forest", glass((0x0F, 0x29, 0x1C), Rgba(0x83, 0xE3, 0xA2, 0xFF))),
            ("sunset", glass((0x35, 0x18, 0x14), Rgba(0xFF, 0xA5, 0x6E, 0xFF))),
            ("rose", glass((0x34, 0x13, 0x28), Rgba(0xFF, 0x98, 0xC8, 0xFF))),
            ("violet", glass((0x22, 0x18, 0x3A), Rgba(0xBE, 0xA6, 0xFF, 0xFF))),
        ]
    }
}

pub fn set_wallpaper_theme(t: Theme) -> bool {
    ThemeRegistry::set_wallpaper_theme(t)
}
