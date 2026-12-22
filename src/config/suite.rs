//! Configuration schemas for Sidebar placement, Battery Charge Alert,
//! Eye Care micro-breaks, Markets ticker, and Developer Hub / GitHub CI.

use serde::Deserialize;

use super::types::OpenOn;
use crate::window::hotkeys::Hotkey;

/// Where a widget module should appear across Valtro's surfaces.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WidgetPlace {
    #[default]
    Sidebar,
    Top,
    Both,
    Off,
}

/// Which surface opens when clicking `More (•••)` in the Top Pill.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MoreTarget {
    #[default]
    Sidebar,
    Topbar,
}

impl MoreTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sidebar => "sidebar",
            Self::Topbar => "topbar",
        }
    }
}

impl WidgetPlace {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sidebar => "sidebar",
            Self::Top => "top",
            Self::Both => "both",
            Self::Off => "off",
        }
    }

    pub fn shows_sidebar(self) -> bool {
        matches!(self, Self::Sidebar | Self::Both)
    }

    pub fn shows_top(self) -> bool {
        matches!(self, Self::Top | Self::Both)
    }
}

/// Interaction mode for opening a widget's connected modal from the Half-Circle Wheel (`[sidebar].trigger`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WheelTrigger {
    #[default]
    Hover,
    Click,
    Both,
}

impl WheelTrigger {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hover => "hover",
            Self::Click => "click",
            Self::Both => "both",
        }
    }

    pub fn allows_hover(self) -> bool {
        matches!(self, Self::Hover | Self::Both)
    }

    pub fn allows_click(self) -> bool {
        matches!(self, Self::Click | Self::Both)
    }
}

/// Optional AC battery threshold alert (`[popups].charge_alert`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ChargeAlert {
    #[default]
    Off,
    #[serde(rename = "80")]
    At80,
    #[serde(rename = "100")]
    At100,
    Both,
}

impl ChargeAlert {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::At80 => "80",
            Self::At100 => "100",
            Self::Both => "both",
        }
    }

    pub fn wants_80(self) -> bool {
        matches!(self, Self::At80 | Self::Both)
    }

    pub fn wants_100(self) -> bool {
        matches!(self, Self::At100 | Self::Both)
    }
}

/// Centered Radial Widget Wheel & per-widget surface placement under `[sidebar]`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct SidebarCfg {
    pub enabled: bool,
    pub more_opens: MoreTarget,
    pub open_on: OpenOn,
    pub trigger: WheelTrigger,
    pub click_outside_close: bool,
    pub key: Hotkey,
    pub network: WidgetPlace,
    pub markets: WidgetPlace,
    pub dev: WidgetPlace,
    pub bluetooth: WidgetPlace,
    pub vitals: WidgetPlace,
    pub eyecare: WidgetPlace,
}

impl Default for SidebarCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            more_opens: MoreTarget::Sidebar,
            open_on: OpenOn::Hover,
            trigger: WheelTrigger::Hover,
            click_outside_close: true,
            key: Hotkey::parse("alt+s").unwrap_or_default(),
            network: WidgetPlace::Sidebar,
            markets: WidgetPlace::Sidebar,
            dev: WidgetPlace::Sidebar,
            bluetooth: WidgetPlace::Sidebar,
            vitals: WidgetPlace::Top,
            eyecare: WidgetPlace::Sidebar,
        }
    }
}

impl SidebarCfg {
    pub fn has_more_widgets(&self) -> bool {
        [self.network, self.markets, self.dev, self.bluetooth, self.vitals, self.eyecare]
            .into_iter()
            .any(|p| p != WidgetPlace::Off)
    }
}

/// Silent activity-aware `20-20-20` Eye Care & Hydration breaks under `[eyecare]`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EyeCareCfg {
    pub enabled: bool,
    pub work_min: u32,
    pub break_sec: u32,
    pub hydration_min: u32,
    pub pause_busy: bool,
}

impl Default for EyeCareCfg {
    fn default() -> Self {
        Self { enabled: false, work_min: 20, break_sec: 20, hydration_min: 45, pause_busy: true }
    }
}

/// Keyless Markets / FX / Crypto & Sports scoreboard configuration under `[markets]`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MarketsCfg {
    pub tickers: Vec<String>,
    pub sports: Vec<String>,
    pub refresh_sec: u32,
}

impl Default for MarketsCfg {
    fn default() -> Self {
        Self {
            tickers: vec!["GOLD".into(), "SILVER".into(), "SENSEX".into(), "NIFTY 50".into(), "USD/INR".into()],
            sports: Vec::new(),
            refresh_sec: 180,
        }
    }
}

/// Developer Hub & GitHub Actions CI Watcher configuration under `[dev]`.
#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct DevCfg {
    pub repos: Vec<String>,
    pub github_token: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;

    #[test]
    fn sidebar_and_suite_sections_parse_cleanly() {
        let c = parse("[sidebar]\ntrigger = \"both\"\nclick_outside_close = false\nmore_opens = \"topbar\"\nnetwork = \"both\"\nvitals = \"sidebar\"\n[popups]\ncharge_alert = \"80\"\n[eyecare]\nenabled = true\nwork_min = 25\n[dev]\nrepos = [\"sandyddeveloper/Valtro\"]").unwrap();
        assert_eq!(c.sidebar.trigger, WheelTrigger::Both);
        assert!(!c.sidebar.click_outside_close);
        assert_eq!(c.sidebar.more_opens, MoreTarget::Topbar);
        assert!(c.sidebar.network.shows_top() && c.sidebar.network.shows_sidebar());
        assert!(c.sidebar.vitals.shows_sidebar() && !c.sidebar.vitals.shows_top());
        assert_eq!(c.popups.charge_alert, ChargeAlert::At80);
        assert!(c.popups.charge_alert.wants_80() && !c.popups.charge_alert.wants_100());
        assert!(c.eyecare.enabled && c.eyecare.work_min == 25);
        assert_eq!(c.dev.repos, ["sandyddeveloper/Valtro"]);
    }
}
