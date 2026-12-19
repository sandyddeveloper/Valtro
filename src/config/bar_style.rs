//! Visual style presets (`[taskbar] style`) for the bottom glass dock.

use serde::Deserialize;

/// Layout mode for the left-side Desktop Apps & Folders popup.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AppsLayout {
    #[default]
    Modal,
    Vertical,
}

impl AppsLayout {
    /// Selectable layouts for the Desktop Apps & Folders popup.
    pub const ALL: [AppsLayout; 2] = [AppsLayout::Modal, AppsLayout::Vertical];

    /// Serialized TOML value for this layout.
    pub fn as_str(self) -> &'static str {
        match self {
            AppsLayout::Modal => "modal",
            AppsLayout::Vertical => "vertical",
        }
    }

    /// Translation key for the Settings selector.
    pub fn label_key(self) -> &'static str {
        match self {
            AppsLayout::Modal => k!("Grid modal"),
            AppsLayout::Vertical => k!("Vertical"),
        }
    }
}

/// Selectable visual presets rendered in Settings -> Taskbar and applied live to the dock.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BarStyle {
    #[default]
    Capsules,
    MacOs,
    Win11,
}

/// Concrete geometry and glass styling metrics derived from a [`BarStyle`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarStyleSpec {
    pub extra_thick: f32,
    pub button_w: f32,
    pub icon: f32,
    pub pad: f32,
    pub status_gap: f32,
    pub radius: f32,
    pub sheen_alpha: u8,
    pub rim_alpha: u8,
    pub capsule_fill: u8,
    pub capsule_stroke: u8,
    pub capsule_round: bool,
    pub clock_capsule: bool,
    pub dot_only: bool,
    pub highlight_r: f32,
}

impl BarStyle {
    /// Ordered list of visual dock presets shown in Settings.
    pub const ALL: [BarStyle; 3] = [BarStyle::Capsules, BarStyle::MacOs, BarStyle::Win11];

    /// Serialized TOML value for this dock style.
    pub fn as_str(self) -> &'static str {
        match self {
            BarStyle::Capsules => "capsules",
            BarStyle::MacOs => "macos",
            BarStyle::Win11 => "win11",
        }
    }

    /// Translation key for the Settings visual card title.
    pub fn label_key(self) -> &'static str {
        match self {
            BarStyle::Capsules => k!("Frosted Capsules"),
            BarStyle::MacOs => k!("macOS Dock"),
            BarStyle::Win11 => k!("Win11 Strip"),
        }
    }

    /// Resolves spacing, corner radius, icon sizing, and glass contrast metrics.
    pub fn spec(self) -> BarStyleSpec {
        match self {
            BarStyle::Capsules => BarStyleSpec {
                extra_thick: 4.0,
                button_w: 40.0,
                icon: 22.0,
                pad: 10.0,
                status_gap: 6.0,
                radius: 16.0,
                sheen_alpha: 0x16,
                rim_alpha: 0x26,
                capsule_fill: 0x14,
                capsule_stroke: 0x1A,
                capsule_round: true,
                clock_capsule: true,
                dot_only: false,
                highlight_r: 9.0,
            },
            BarStyle::MacOs => BarStyleSpec {
                extra_thick: 8.0,
                button_w: 44.0,
                icon: 25.0,
                pad: 12.0,
                status_gap: 6.0,
                radius: 18.0,
                sheen_alpha: 0x14,
                rim_alpha: 0x20,
                capsule_fill: 0x0C,
                capsule_stroke: 0x10,
                capsule_round: true,
                clock_capsule: false,
                dot_only: true,
                highlight_r: 11.0,
            },
            BarStyle::Win11 => BarStyleSpec {
                extra_thick: 0.0,
                button_w: 36.0,
                icon: 20.0,
                pad: 6.0,
                status_gap: 4.0,
                radius: 14.0,
                sheen_alpha: 0x0C,
                rim_alpha: 0x1A,
                capsule_fill: 0x10,
                capsule_stroke: 0x16,
                capsule_round: false,
                clock_capsule: true,
                dot_only: false,
                highlight_r: 7.0,
            },
        }
    }
}
