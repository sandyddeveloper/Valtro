//! Core configuration primitives: colors, general preferences, and island geometry settings.

use serde::{Deserialize, Deserializer};

use crate::window::hotkeys::Hotkey;

/// RGBA color parsed from `"#RRGGBB"` or `"#RRGGBBAA"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    /// Parses a `#RRGGBB` or `#RRGGBBAA` hex string.
    pub fn parse(s: &str) -> Option<Rgba> {
        let hex = s.strip_prefix('#')?;
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) { return None; }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        match hex.len() { 6 => Some(Rgba(byte(0)?, byte(2)?, byte(4)?, 0xFF)), 8 => Some(Rgba(byte(0)?, byte(2)?, byte(4)?, byte(6)?)), _ => None }
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgba::parse(&s).ok_or_else(|| {
            serde::de::Error::custom(format!("invalid colour {s:?}, expected \"#RRGGBB\" or \"#RRGGBBAA\""))
        })
    }
}

/// Monitor selection policy for the island.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FollowMode {
    #[default]
    Follow,
    Primary,
    Fixed,
}

/// Visual shape of the island.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Floating,
    #[default]
    Hanging,
}

/// Interaction that opens the closed island.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OpenOn {
    #[default]
    Hover,
    Click,
}

/// Appearance of the closed island when idle.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Idle {
    #[default]
    Clock,
    Line,
    Pill,
    Hidden,
}

/// Behavior when a maximized window lies beneath the island.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Dodge {
    #[default]
    Slim,
    Off,
}

/// Island background rendering mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Backdrop {
    #[default]
    Glass,
    Solid,
}

/// Task Manager process sort criterion.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SortBy {
    #[default]
    Cpu,
    Memory,
}

/// Preferred clock display format across the island, taskbar, and calendar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TimeFormat {
    #[default]
    System,
    #[serde(rename = "12h")]
    H12,
    #[serde(rename = "24h")]
    H24,
}

impl TimeFormat {
    /// Serialized TOML value for this time format.
    pub fn as_str(self) -> &'static str {
        match self { TimeFormat::System => "system", TimeFormat::H12 => "12h", TimeFormat::H24 => "24h" }
    }
    /// Converts an integer code back to `TimeFormat`.
    pub fn from_u8(v: u8) -> Self {
        match v { 1 => TimeFormat::H12, 2 => TimeFormat::H24, _ => TimeFormat::System }
    }
}

/// Global application settings under `[general]`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    pub start_with_windows: bool,
    pub fast_startup: bool,
    pub updates: bool,
    pub auto_update: bool,
    pub show_whats_new: bool,
    pub show_tray_icon: bool,
    pub follow: FollowMode,
    pub fixed_monitor: Option<String>,
    pub language: String,
    pub time_format: TimeFormat,
    pub text_scale: f32,
    pub show_advanced: bool,
    pub first_run_done: bool,
    pub windows_accent: bool,
    pub chameleon: bool,
    pub new_year_countdown: bool,
}

pub const TEXT_SCALE_MIN: f32 = 90.0;
pub const TEXT_SCALE_MAX: f32 = 135.0;

impl Default for General {
    fn default() -> Self {
        Self {
            start_with_windows: true,
            fast_startup: false,
            updates: true,
            auto_update: true,
            show_whats_new: true,
            show_tray_icon: true,
            follow: FollowMode::Follow,
            fixed_monitor: None,
            language: crate::i18n::SYSTEM.to_string(),
            time_format: TimeFormat::System,
            text_scale: 100.0,
            show_advanced: false,
            first_run_done: false,
            windows_accent: false,
            chameleon: false,
            new_year_countdown: true,
        }
    }
}

/// Minimum and maximum idle clock scaling percentages.
pub const CLOCK_SIZE_MIN: f32 = 100.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AmbientEffect {
    #[default]
    Snowfall,
    Blizzard,
    Rain,
    FrostOnly,
    Embers,
    Blossoms,
    Confetti,
    Auto,
}

impl AmbientEffect {
    pub fn name(self) -> &'static str {
        match self {
            AmbientEffect::Snowfall => "snowfall",
            AmbientEffect::Blizzard => "blizzard",
            AmbientEffect::Rain => "rain",
            AmbientEffect::FrostOnly => "frost_only",
            AmbientEffect::Embers => "embers",
            AmbientEffect::Blossoms => "blossoms",
            AmbientEffect::Confetti => "confetti",
            AmbientEffect::Auto => "auto",
        }
    }
}
pub const CLOCK_SIZE_MAX: f32 = 150.0;

/// Island geometry and behavior settings under `[island]` (values in DIPs).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct IslandCfg {
    pub shape: Shape,
    pub collapsed_w: f32,
    pub collapsed_h: f32,
    pub expanded_w: f32,
    pub expanded_h: f32,
    pub radius_collapsed: f32,
    pub radius_expanded: f32,
    pub top_offset: f32,
    pub collapse_delay_ms: u32,
    pub open_on: OpenOn,
    pub key: Hotkey,
    pub hover_delay_ms: u32,
    pub hide_in_fullscreen: bool,
    pub fullscreen_clock: bool,
    pub dodge: Dodge,
    pub idle: Idle,
    pub slim_w: f32,
    pub slim_h: f32,
    pub solid: bool,
    pub opacity: Option<f32>,
    pub music_line: bool,
    pub music_title: bool,
    pub reserve: bool,
    pub clock_size: f32,
    pub snow: bool,
    pub effect: AmbientEffect,
    pub snow_wind: f32,
    pub snow_density: f32,
    pub privacy_bar: bool,
    pub pill_downloads: bool,
    pub pill_note: bool,
    pub pill_markets: bool,
    pub pill_ci: bool,
    pub pill_eyecare: bool,
}

impl IslandCfg {
    /// Clamped scale factor (`1.0..=1.5`) for the closed idle clock pill.
    pub fn clock_scale(&self) -> f32 { self.clock_size.clamp(CLOCK_SIZE_MIN, CLOCK_SIZE_MAX) / 100.0 }
}

impl Default for IslandCfg {
    fn default() -> Self {
        Self {
            shape: Shape::Hanging,
            collapsed_w: 200.0,
            collapsed_h: 34.0,
            expanded_w: 560.0,
            expanded_h: 260.0,
            radius_collapsed: 17.0,
            radius_expanded: 28.0,
            top_offset: 8.0,
            collapse_delay_ms: 350,
            open_on: OpenOn::Hover,
            key: Hotkey::default(),
            hover_delay_ms: 250,
            hide_in_fullscreen: true,
            fullscreen_clock: false,
            dodge: Dodge::Slim,
            idle: Idle::Clock,
            slim_w: 120.0,
            slim_h: 6.0,
            solid: false,
            opacity: None,
            music_line: false,
            music_title: false,
            reserve: false,
            clock_size: CLOCK_SIZE_MIN,
            snow: false,
            effect: AmbientEffect::Snowfall,
            snow_wind: 0.0,
            snow_density: 1.0,
            privacy_bar: true,
            pill_downloads: true,
            pill_note: true,
            pill_markets: false,
            pill_ci: false,
            pill_eyecare: false,
        }
    }
}
