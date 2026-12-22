//! Panel-specific configuration sections and panel ordering migration helpers.

use serde::Deserialize;

use super::suite::ChargeAlert;

use super::types::SortBy;
use crate::wallpaper::sources::Section;
use crate::window::hotkeys::Hotkey;

/// Default tab order shown in the expanded island.
pub const PANELS: [&str; 17] = [
    "music", "search", "ai", "phone", "calendar", "todo", "notes", "widgets", "vitals", "wallpapers",
    "tools", "shelf", "taskmgr", "screentime", "clipboard", "notifications", "controls",
];

/// Version marker for automatic migration of newly introduced tabs.
pub const PANELS_VERSION: u32 = 4;

pub const LATER_PANELS: [(&str, u32); 6] = [
    ("notes", 1),
    ("shelf", 1),
    ("screentime", 1),
    ("todo", 2),
    ("phone", 3),
    ("vitals", 4),
];

/// Inserts `name` into a custom `panels` list at its canonical relative position.
pub fn with_panel(list: &[String], name: &str) -> Vec<String> {
    let mut out: Vec<String> = list.iter().filter(|p| p.as_str() != name).cloned().collect();
    let before = PANELS.iter().position(|p| *p == name).unwrap_or(PANELS.len());
    let at = PANELS[..before]
        .iter()
        .rev()
        .find_map(|b| out.iter().position(|p| p == b))
        .map_or(0, |i| i + 1);
    out.insert(at, name.to_string());
    out
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PopupsCfg {
    pub volume: bool,
    pub mic: bool,
    pub caps_lock: bool,
    pub brightness: bool,
    pub bluetooth: bool,
    pub bluetooth_gone: bool,
    pub notifications: bool,
    pub phone: bool,
    pub wifi: bool,
    pub charge_alert: ChargeAlert,
    pub duration_ms: u32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SoundsCfg {
    pub repeat_until_off: bool,
    pub calendar_events: bool,
    pub volume: u8,
    pub timer_tone: String,
    pub timer_custom: String,
    pub reminder_tone: String,
    pub reminder_custom: String,
}

impl Default for SoundsCfg {
    fn default() -> Self {
        Self {
            repeat_until_off: true,
            calendar_events: true,
            volume: 85,
            timer_tone: "radar".into(),
            timer_custom: String::new(),
            reminder_tone: "chime".into(),
            reminder_custom: String::new(),
        }
    }
}

impl Default for PopupsCfg {
    fn default() -> Self {
        Self {
            volume: true,
            mic: true,
            caps_lock: true,
            brightness: true,
            bluetooth: true,
            bluetooth_gone: false,
            notifications: true,
            phone: true,
            wifi: false,
            charge_alert: ChargeAlert::Off,
            duration_ms: 1500,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct MusicCfg {
    pub lyrics: bool,
    pub closed_lyrics: bool,
    pub tint: bool,
    pub player: String,
    pub icons_only: bool,
    pub clock: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct AiCfg {
    pub hidden: Vec<String>,
    pub order: Vec<String>,
    pub apps: Vec<AiApp>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct AiApp {
    pub name: String,
    pub target: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CalendarCfg {
    pub notes: bool,
}

impl Default for CalendarCfg {
    fn default() -> Self {
        Self { notes: true }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClipboardCfg {
    pub enabled: bool,
    pub max_items: usize,
    pub capture_private: bool,
    pub paste_on_click: bool,
    pub skip_apps: Vec<String>,
}

impl Default for ClipboardCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            max_items: 200,
            capture_private: !crate::store::STORE,
            paste_on_click: true,
            skip_apps: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NotificationsCfg {
    pub enabled: bool,
    pub muted_apps: Vec<String>,
    pub without_banners: bool,
}

impl Default for NotificationsCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            muted_apps: Vec::new(),
            without_banners: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TaskMgrCfg {
    pub rows: usize,
    pub sort: SortBy,
}

impl Default for TaskMgrCfg {
    fn default() -> Self {
        Self { rows: 8, sort: SortBy::Cpu }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TempUnit {
    #[default]
    Auto,
    Celsius,
    Fahrenheit,
}

impl TempUnit {
    pub fn name(self) -> &'static str {
        match self {
            TempUnit::Auto => "auto",
            TempUnit::Celsius => "celsius",
            TempUnit::Fahrenheit => "fahrenheit",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WidgetsCfg {
    pub place: String,
    pub units: TempUnit,
    pub auto_location: bool,
}

impl Default for WidgetsCfg {
    fn default() -> Self {
        Self { place: String::new(), units: TempUnit::default(), auto_location: true }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperQuality {
    #[default]
    Best8K,
    Native,
}

impl WallpaperQuality {
    pub fn name(self) -> &'static str {
        match self {
            Self::Best8K => "best8k",
            Self::Native => "native",
        }
    }

    pub fn max_save(self) -> Option<(u32, u32)> {
        (self == Self::Best8K).then_some((7680, 4320))
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct WallpapersCfg {
    pub daily: bool,
    pub from: Section,
    pub keyword: String,
    pub quality: WallpaperQuality,
}

impl WallpapersCfg {
    pub fn section(&self) -> Option<Section> {
        self.daily.then_some(self.from)
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PreviewCfg {
    pub enabled: bool,
}

impl Default for PreviewCfg {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SearchCfg {
    pub key: Hotkey,
}

impl Default for SearchCfg {
    fn default() -> Self {
        Self { key: Hotkey::parse("alt+space").unwrap_or_default() }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScreenshotsCfg {
    pub key: Hotkey,
    pub copy: bool,
}

impl Default for ScreenshotsCfg {
    fn default() -> Self {
        Self { key: Hotkey::parse("ctrl+printscreen").unwrap_or_default(), copy: true }
    }
}
