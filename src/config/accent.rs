//! Tracks Windows' system accent color and adapts it for readability on any theme tint.

use std::collections::BTreeSet;
use std::sync::Mutex;

use super::theme::{ACCENT, WALLPAPER_THEME};
use super::{Config, Rgba};

static WINDOWS: Mutex<Option<Rgba>> = Mutex::new(None);

/// Encapsulates reading, caching, and contrast-adapting Windows' accent color.
pub struct AccentAdapter;

impl AccentAdapter {
    /// Stores `now` as the active Windows accent color; returns true if it changed.
    pub fn set(now: Option<Rgba>) -> bool {
        let mut kept = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        let changed = *kept != now;
        *kept = now;
        changed
    }

    /// Reads Windows' current accent color via `UISettings`.
    pub fn read() -> Option<Rgba> {
        use windows::UI::ViewManagement::{UIColorType, UISettings};
        let c = UISettings::new().ok()?.GetColorValue(UIColorType::Accent).ok()?;
        Some(Rgba(c.R, c.G, c.B, 0xFF))
    }

    fn kept() -> Option<Rgba> {
        let mut kept = WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
        if kept.is_none() {
            *kept = Self::read();
        }
        *kept
    }

    /// Returns `(all_user_theme_names, user_themes_with_explicit_accent)` from raw TOML.
    pub fn named_in(text: &str) -> (BTreeSet<String>, BTreeSet<String>) {
        let table: toml::Table = toml::from_str(text).unwrap_or_default();
        let Some(themes) = table.get("themes").and_then(|t| t.as_table()) else {
            return Default::default();
        };
        let all = themes.keys().cloned().collect();
        let with_accent = themes
            .iter()
            .filter(|(_, t)| t.get("accent").is_some())
            .map(|(n, _)| n.clone())
            .collect();
        (all, with_accent)
    }

    /// Applies Chameleon wallpaper palette or Windows' accent color across themes.
    pub fn apply(cfg: &mut Config, text: &str) {
        let (own, own_accent) = Self::named_in(text);
        if cfg.general.chameleon {
            let wall = super::ThemeRegistry::wallpaper_theme();
            for (name, theme) in cfg.themes.iter_mut() {
                if !own_accent.contains(name) && name != WALLPAPER_THEME {
                    if name == "glass" && !own.contains(name) {
                        theme.tint = mix_tint(theme.tint, wall.tint, 0.45);
                    }
                    theme.accent = Self::readable_on(wall.accent, theme.tint);
                }
            }
            return;
        }
        if !cfg.general.windows_accent {
            return;
        }
        let Some(windows) = Self::kept() else { return };
        for (name, theme) in cfg.themes.iter_mut() {
            let chooses = own_accent.contains(name)
                || name == WALLPAPER_THEME
                || (!own.contains(name) && theme.accent != ACCENT);
            if !chooses {
                theme.accent = Self::readable_on(windows, theme.tint);
            }
        }
    }

    /// Adjusts `accent` brightness along its hue until it reads cleanly against `bg`.
    pub fn readable_on(accent: Rgba, bg: Rgba) -> Rgba {
        let bg_l = luminance(bg);
        let (lo, hi) = if bg_l < 0.4 {
            ((TEXT_CONTRAST * (bg_l + 0.05) - 0.05).max(MIN_FOR_INK), 1.0)
        } else {
            (MIN_FOR_INK, ((bg_l + 0.05) / TEXT_CONTRAST - 0.05).max(MIN_FOR_INK))
        };
        let white = Rgba(0xFF, 0xFF, 0xFF, 0xFF);
        let black = Rgba(0, 0, 0, 0xFF);
        let l = luminance(accent);
        let (toward, ok): (Rgba, fn(f32, f32, f32) -> bool) = if l < lo {
            (white, |now, lo, _| now >= lo)
        } else if l > hi {
            (black, |now, _, hi| now <= hi)
        } else {
            return Rgba(accent.0, accent.1, accent.2, 0xFF);
        };
        (1..=50)
            .map(|i| mix(accent, toward, i as f32 / 50.0))
            .find(|c| ok(luminance(*c), lo, hi))
            .unwrap_or(toward)
    }
}

const MIN_FOR_INK: f32 = 0.136;
const TEXT_CONTRAST: f32 = 4.5;

fn luminance(c: Rgba) -> f32 {
    let lin = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c.0) + 0.7152 * lin(c.1) + 0.0722 * lin(c.2)
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let lerp = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Rgba(lerp(a.0, b.0), lerp(a.1, b.1), lerp(a.2, b.2), 0xFF)
}

fn mix_tint(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let lerp = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Rgba(lerp(a.0, b.0), lerp(a.1, b.1), lerp(a.2, b.2), a.3)
}

pub fn set(now: Option<Rgba>) -> bool { AccentAdapter::set(now) }
pub fn read() -> Option<Rgba> { AccentAdapter::read() }
pub fn named_in(text: &str) -> (BTreeSet<String>, BTreeSet<String>) { AccentAdapter::named_in(text) }
pub fn apply(cfg: &mut Config, text: &str) { AccentAdapter::apply(cfg, text); }
pub fn readable_on(accent: Rgba, bg: Rgba) -> Rgba { AccentAdapter::readable_on(accent, bg) }

#[cfg(test)]
mod tests {
    use super::super::theme::INK;
    use super::*;
    use crate::config::parse;

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let (x, y) = (luminance(a) + 0.05, luminance(b) + 0.05);
        x.max(y) / x.min(y)
    }

    static LOCK: Mutex<()> = Mutex::new(());
    const DARK: Rgba = Rgba(0x1C, 0x1C, 0x1E, 0xB8);
    const LIGHT: Rgba = Rgba(0xF2, 0xF2, 0xF7, 0xB3);

    #[test]
    fn a_colour_that_already_reads_is_left_alone() {
        assert_eq!(readable_on(Rgba(0x4C, 0xC2, 0xFF, 0xFF), DARK), Rgba(0x4C, 0xC2, 0xFF, 0xFF));
    }

    #[test]
    fn a_very_dark_accent_is_lightened_on_dark_glass() {
        let out = readable_on(Rgba(0x00, 0x18, 0x40, 0xFF), DARK);
        assert!(contrast(out, DARK) >= TEXT_CONTRAST - 0.05, "{out:?}");
        assert!(out.2 > out.0);
    }

    #[test]
    fn a_very_light_accent_is_darkened_on_the_light_theme() {
        let out = readable_on(Rgba(0xFF, 0xF2, 0x7A, 0xFF), LIGHT);
        assert!(contrast(out, LIGHT) >= TEXT_CONTRAST - 0.05, "{out:?}");
        assert!(contrast(out, INK) >= 2.9, "{out:?}");
    }

    #[test]
    fn a_black_accent_gets_light_enough_for_ink_on_the_light_theme() {
        let out = readable_on(Rgba(0, 0, 0, 0xFF), LIGHT);
        assert!(contrast(out, INK) >= 2.9 && contrast(out, LIGHT) >= 4.0, "{out:?}");
    }

    #[test]
    fn every_extreme_reads_on_every_built_in_background() {
        let backgrounds = [DARK, LIGHT, Rgba(0, 0, 0, 0xFF), Rgba(0x2B, 0x2B, 0x2E, 0xFF), Rgba(0x0B, 0x25, 0x3B, 0xB8)];
        for bg in backgrounds {
            for c in [Rgba(0, 0, 0, 0xFF), Rgba(0xFF, 0xFF, 0xFF, 0xFF), Rgba(0xFF, 0xFF, 0, 0xFF), Rgba(0, 0, 0xA0, 0xFF), Rgba(0x80, 0x80, 0x80, 0xFF)] {
                assert!(contrast(readable_on(c, bg), bg) >= 3.9);
            }
        }
    }

    #[test]
    fn windows_colour_goes_to_themes_that_do_not_choose_one() {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let win = Rgba(0xD8, 0x3B, 0x01, 0xFF);
        set(Some(win));
        let text = "[general]\nwindows_accent = true\n[themes.mine]\ntint = \"#101010\"\n[themes.picked]\naccent = \"#112233\"\n";
        let cfg = parse(text).unwrap();
        for n in ["glass", "light", "mine"] {
            assert_eq!(cfg.themes[n].accent, readable_on(win, cfg.themes[n].tint), "{n}");
        }
        assert_eq!(cfg.themes["picked"].accent, Rgba(0x11, 0x22, 0x33, 0xFF));
        for n in ["ocean", "forest", "sunset", "rose", "violet", "mono"] {
            assert_ne!(cfg.themes[n].accent, readable_on(win, cfg.themes[n].tint), "{n}");
        }
        let off = parse("[themes.mine]\ntint = \"#101010\"\n").unwrap();
        assert_eq!(off.themes["mine"].accent, ACCENT);
        assert_eq!(off.themes["glass"].accent, ACCENT);
        assert!(set(Some(Rgba(0, 0x78, 0xD4, 0xFF))));
        assert!(!set(Some(Rgba(0, 0x78, 0xD4, 0xFF))));
        let cfg = parse(text).unwrap();
        assert_eq!(cfg.themes["glass"].accent, readable_on(Rgba(0, 0x78, 0xD4, 0xFF), cfg.themes["glass"].tint));
    }

    #[test]
    fn the_wallpaper_theme_keeps_the_pictures_colour() {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set(Some(Rgba(0xD8, 0x3B, 0x01, 0xFF)));
        let cfg = parse("[general]\nwindows_accent = true\n").unwrap();
        assert_ne!(cfg.themes[WALLPAPER_THEME].accent, readable_on(Rgba(0xD8, 0x3B, 0x01, 0xFF), cfg.themes[WALLPAPER_THEME].tint));
    }

    #[test]
    fn chameleon_adapts_accents_and_mixes_glass_tint() {
        let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = super::super::ThemeRegistry::wallpaper_theme();
        let wall = super::super::Theme {
            backdrop: super::super::Backdrop::Glass,
            tint: Rgba(0x20, 0x70, 0x90, 0x80),
            text: Rgba(0xFF, 0xFF, 0xFF, 0xFF),
            subtext: Rgba(0xFF, 0xFF, 0xFF, 0x99),
            accent: Rgba(0xFF, 0x44, 0x88, 0xFF),
            chosen: false,
        };
        super::super::ThemeRegistry::set_wallpaper_theme(wall.clone());
        let text = "[general]\nchameleon = true\n[themes.ocean]\naccent = \"#112233\"\n";
        let cfg = parse(text).unwrap();
        let plain = parse("").unwrap();
        assert_eq!(cfg.themes["glass"].accent, readable_on(wall.accent, cfg.themes["glass"].tint));
        assert_ne!(cfg.themes["glass"].tint, plain.themes["glass"].tint);
        assert_eq!(cfg.themes["sunset"].accent, readable_on(wall.accent, cfg.themes["sunset"].tint));
        assert_eq!(cfg.themes["ocean"].accent, Rgba(0x11, 0x22, 0x33, 0xFF));
        super::super::ThemeRegistry::set_wallpaper_theme(prev);
    }
}
