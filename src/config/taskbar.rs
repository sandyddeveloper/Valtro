//! Dock (`[taskbar]`) configuration types, defaults, and status item ordering.

use serde::Deserialize;

use super::bar_style::{AppsLayout, BarStyle};
use super::types::AmbientEffect;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VerticalAlign {
    #[default]
    Centre,
    Top,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarMonitors {
    #[default]
    All,
    Primary,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarEdge {
    #[default]
    Auto,
    Bottom,
    Top,
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarHide {
    Off,
    Apps,
    #[default]
    Maximized,
    Always,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BatteryOpens {
    #[default]
    Island,
    Windows,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarWidth {
    #[default]
    Fit,
    Full,
    Maximized,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum QuickButton {
    #[default]
    Auto,
    Always,
    Never,
}

impl QuickButton {
    pub fn shows(self, has_battery: bool) -> bool {
        match self {
            QuickButton::Auto => !has_battery,
            QuickButton::Always => true,
            QuickButton::Never => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StartLogo {
    #[default]
    Accent,
    Windows,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarSpeed {
    Calm,
    #[default]
    Normal,
    Quick,
}

impl BarSpeed {
    /// Multiplier for dock animation durations.
    pub fn pace(self) -> f32 {
        match self {
            BarSpeed::Calm => 1.5,
            BarSpeed::Normal => 1.0,
            BarSpeed::Quick => 0.6,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarApps {
    #[default]
    All,
    Screen,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarShape {
    #[default]
    Notch,
    Island,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatusItem {
    Tray,
    Mic,
    Network,
    Sound,
    Language,
    Battery,
    Quick,
    Clock,
}

pub const DEFAULT_STATUS_ORDER: [StatusItem; 8] = [
    StatusItem::Tray, StatusItem::Mic, StatusItem::Language, StatusItem::Network,
    StatusItem::Sound, StatusItem::Quick, StatusItem::Battery, StatusItem::Clock,
];

/// Deduplicates `configured` and appends any missing default status items.
pub fn normalize_status_order(configured: &[StatusItem]) -> Vec<StatusItem> {
    let mut order = Vec::with_capacity(DEFAULT_STATUS_ORDER.len());
    for &item in configured.iter().chain(&DEFAULT_STATUS_ORDER) {
        if !order.contains(&item) {
            order.push(item);
        }
    }
    order
}

/// Resolves the normalized 8-item dock status tray layout.
pub fn resolved_status_order(configured: &[StatusItem]) -> [StatusItem; 8] {
    normalize_status_order(configured).try_into().expect("each status item appears once")
}

/// Dock configuration under `[taskbar]`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TaskbarCfg {
    pub enabled: bool,
    pub preview: bool,
    pub style: BarStyle,
    pub monitors: BarMonitors,
    pub shape: BarShape,
    pub edge: BarEdge,
    pub autohide: bool,
    pub under: bool,
    pub hide: BarHide,
    pub right_handle: bool,
    pub apps: BarApps,
    pub tray: BarMonitors,
    pub badges: bool,
    pub zoom: bool,
    pub speed: BarSpeed,
    pub vertical_align: VerticalAlign,
    pub desktop: bool,
    pub desktop_line: bool,
    pub search: bool,
    pub mic: bool,
    pub network: bool,
    pub net_speed: bool,
    pub sound: bool,
    pub quick: QuickButton,
    pub battery: BatteryOpens,
    pub language: bool,
    pub start_logo: StartLogo,
    pub start: bool,
    pub apps_button: bool,
    pub workspaces: bool,
    pub clean_desktop: bool,
    pub apps_layout: AppsLayout,
    pub width: BarWidth,
    pub clock: bool,
    pub wheel_volume: bool,
    pub height: f32,
    pub gap: f32,
    pub icons: f32,
    pub pinned: Option<Vec<String>>,
    pub windows_pins: Option<Vec<String>>,
    pub tray_order: Vec<String>,
    pub status_order: Vec<StatusItem>,
    pub snow: bool,
    pub effect: AmbientEffect,
    pub snow_wind: f32,
    pub snow_density: f32,
}

impl Default for TaskbarCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            preview: false,
            style: BarStyle::Capsules,
            monitors: BarMonitors::All,
            shape: BarShape::Island,
            edge: BarEdge::Auto,
            autohide: false,
            under: false,
            hide: BarHide::Maximized,
            right_handle: false,
            apps: BarApps::All,
            tray: BarMonitors::Primary,
            badges: true,
            zoom: true,
            speed: BarSpeed::Normal,
            vertical_align: VerticalAlign::Centre,
            desktop: false,
            desktop_line: true,
            search: true,
            mic: true,
            network: true,
            net_speed: false,
            sound: true,
            quick: QuickButton::Auto,
            battery: BatteryOpens::Island,
            language: true,
            start_logo: StartLogo::Accent,
            start: true,
            apps_button: true,
            workspaces: true,
            clean_desktop: true,
            apps_layout: AppsLayout::Modal,
            width: BarWidth::Fit,
            clock: true,
            wheel_volume: false,
            height: 48.0,
            gap: 8.0,
            icons: 100.0,
            pinned: None,
            windows_pins: None,
            tray_order: Vec::new(),
            status_order: Vec::new(),
            snow: false,
            effect: AmbientEffect::Snowfall,
            snow_wind: 0.0,
            snow_density: 1.0,
        }
    }
}

impl TaskbarCfg {
    /// Returns true when maximized windows stop short of the dock instead of sliding under it.
    pub fn keeps_room(&self) -> bool {
        self.hiding() == BarHide::Off && !self.under
    }

    pub fn hiding(&self) -> BarHide {
        if self.autohide { self.hide } else { BarHide::Off }
    }

    pub fn height_dip(&self) -> f32 {
        self.height.clamp(32.0, 72.0)
    }

    /// Dock thickness in DIPs including the chosen style preset's ergonomic height.
    pub fn effective_height_dip(&self) -> f32 {
        (self.height_dip() + self.style.spec().extra_thick).clamp(32.0, 80.0)
    }

    pub fn icon_scale(&self) -> f32 {
        self.icons.clamp(100.0, 150.0) / 100.0
    }

    pub fn gap_dip(&self) -> f32 {
        match self.shape {
            BarShape::Notch => 0.0,
            BarShape::Island => self.gap.clamp(0.0, 24.0),
        }
    }
}
