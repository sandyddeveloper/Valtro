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

/// Default ordering of the six radial widget wheel slots.
pub const DEFAULT_WHEEL_ORDER: [&str; 6] = ["markets", "network", "bluetooth", "eyecare", "dev", "vitals"];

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
    pub order: Vec<String>,
    pub pinned: Vec<String>,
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
            open_on: OpenOn::Click,
            trigger: WheelTrigger::Hover,
            click_outside_close: true,
            key: Hotkey::parse("alt+s").unwrap_or_default(),
            order: DEFAULT_WHEEL_ORDER.map(String::from).to_vec(),
            pinned: Vec::new(),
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

    pub fn place_of(&self, name: &str) -> WidgetPlace {
        match name { "markets" => self.markets, "network" => self.network, "bluetooth" => self.bluetooth, "eyecare" => self.eyecare, "dev" => self.dev, "vitals" => self.vitals, _ => WidgetPlace::Off }
    }

    pub fn resolved_order(&self) -> Vec<String> {
        let mut base: Vec<String> = self.order.iter().map(|s| s.trim().to_ascii_lowercase()).filter(|n| DEFAULT_WHEEL_ORDER.contains(&n.as_str())).fold(Vec::new(), |mut v, n| { if !v.contains(&n) { v.push(n); } v });
        for name in DEFAULT_WHEEL_ORDER { if !base.iter().any(|b| b == name) { base.push(name.to_string()); } }
        let (mut pin, mut rest) = (Vec::new(), Vec::new());
        for name in base { if self.pinned.iter().any(|p| p.eq_ignore_ascii_case(&name)) { pin.push(name); } else { rest.push(name); } }
        pin.extend(rest);
        pin
    }

    pub fn moved_order(&self, name: &str, delta: i32) -> Vec<String> {
        let mut list = self.resolved_order();
        if let Some(idx) = list.iter().position(|n| n.eq_ignore_ascii_case(name)) {
            let target = (idx as i32 + delta).clamp(0, list.len().saturating_sub(1) as i32) as usize;
            list.swap(idx, target);
        }
        list
    }

    pub fn toggled_pinned(&self, name: &str) -> Vec<String> {
        let mut out: Vec<String> = self.pinned.iter().map(|s| s.to_ascii_lowercase()).collect();
        if let Some(i) = out.iter().position(|n| n == name) { out.remove(i); } else { out.push(name.to_ascii_lowercase()); }
        out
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

    #[test]
    fn wheel_order_pins_and_moves_widgets_deterministically() {
        let mut s = SidebarCfg::default();
        assert_eq!(s.resolved_order(), ["markets", "network", "bluetooth", "eyecare", "dev", "vitals"]);
        s.pinned = s.toggled_pinned("dev");
        assert_eq!(s.resolved_order()[0], "dev");
        let moved = s.moved_order("markets", 1);
        assert_eq!(moved[1], "network");
        assert_eq!(moved[2], "markets");
    }
}
