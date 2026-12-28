//! Live-reloaded TOML configuration manager (`data/config.toml`).

pub mod accent;
pub mod bar_style;
pub mod notifications;
pub mod phone;
pub mod sections;
pub mod suite;
pub mod taskbar;
pub mod theme;
pub mod types;
pub mod vitals;
pub mod watch;

#[cfg(test)]
mod tests_core;
#[cfg(test)]
mod tests_taskbar;

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use serde::Deserialize;

pub use notifications::NotificationsCfg;
pub use sections::{
    AiApp, AiCfg, CalendarCfg, ClipboardCfg, LATER_PANELS, MusicCfg, PANELS,
    PANELS_VERSION, PopupsCfg, PreviewCfg, ScreenshotsCfg, SearchCfg, SoundsCfg, TaskMgrCfg, TempUnit,
    WallpaperQuality, WallpapersCfg, WidgetsCfg, with_panel,
};
pub use phone::PhoneCfg;
pub use suite::{ChargeAlert, DevCfg, EyeCareCfg, MarketsCfg, MoreTarget, SidebarCfg, WidgetPlace};
#[cfg(test)]
pub use suite::WheelTrigger;
pub use vitals::VitalsCfg;
pub use bar_style::{AppsLayout, BarStyle, BarStyleSpec};
pub use taskbar::{
    BarApps, BarEdge, BarHide, BarMonitors, BarShape, BarSpeed, BarWidth, BatteryOpens,
    DEFAULT_STATUS_ORDER, QuickButton, StartLogo, StatusItem, TaskbarCfg, VerticalAlign,
    resolved_status_order,
};
#[cfg(test)]
pub use taskbar::normalize_status_order;
pub use theme::{OPACITY_MIN, Theme, ThemeRegistry, WALLPAPER_THEME, set_wallpaper_theme};
pub use types::{
    AmbientEffect, Backdrop, CLOCK_SIZE_MAX, CLOCK_SIZE_MIN, Dodge, FollowMode, General, Idle, IslandCfg,
    OpenOn, Rgba, Shape, SortBy, TimeFormat,
};

/// Root application configuration deserialized from `data/config.toml`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub general: General,
    pub island: IslandCfg,
    pub theme: String,
    pub themes: BTreeMap<String, Theme>,
    pub panels: Vec<String>,
    pub panels_version: u32,
    pub config_version: u32,
    pub active_tab_tag: String,
    pub tab_tags: BTreeMap<String, Vec<String>>,
    pub popups: PopupsCfg,
    pub sounds: SoundsCfg,
    pub music: MusicCfg,
    pub calendar: CalendarCfg,
    pub clipboard: ClipboardCfg,
    pub notifications: NotificationsCfg,
    pub taskmgr: TaskMgrCfg,
    pub taskbar: TaskbarCfg,
    pub phone: PhoneCfg,
    pub widgets: WidgetsCfg,
    pub vitals: VitalsCfg,
    pub wallpapers: WallpapersCfg,
    pub search: SearchCfg,
    pub preview: PreviewCfg,
    pub screenshots: ScreenshotsCfg,
    pub ai: AiCfg,
    pub sidebar: SidebarCfg,
    pub eyecare: EyeCareCfg,
    pub markets: MarketsCfg,
    pub dev: DevCfg,
    /// Ignored legacy `[guardian]` section so older `config.toml` files still parse.
    #[serde(default)]
    pub guardian: LegacyGuardian,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct LegacyGuardian {}

impl Default for Config {
    fn default() -> Self {
        let mut cfg = Self {
            general: General::default(),
            island: IslandCfg::default(),
            theme: "glass".into(),
            themes: BTreeMap::new(),
            panels: PANELS.map(String::from).to_vec(),
            panels_version: 0,
            config_version: 0,
            active_tab_tag: String::new(),
            tab_tags: BTreeMap::new(),
            popups: PopupsCfg::default(),
            sounds: SoundsCfg::default(),
            music: MusicCfg::default(),
            calendar: CalendarCfg::default(),
            clipboard: ClipboardCfg::default(),
            notifications: NotificationsCfg::default(),
            taskmgr: TaskMgrCfg::default(),
            taskbar: TaskbarCfg::default(),
            phone: PhoneCfg::default(),
            widgets: WidgetsCfg::default(),
            vitals: VitalsCfg::default(),
            wallpapers: WallpapersCfg::default(),
            search: SearchCfg::default(),
            preview: PreviewCfg::default(),
            screenshots: ScreenshotsCfg::default(),
            ai: AiCfg::default(),
            sidebar: SidebarCfg::default(),
            eyecare: EyeCareCfg::default(),
            markets: MarketsCfg::default(),
            dev: DevCfg::default(),
            guardian: LegacyGuardian {},
        };
        cfg.add_builtin_themes();
        cfg
    }
}

impl Config {
    fn add_builtin_themes(&mut self) {
        for (name, theme) in ThemeRegistry::builtins() {
            self.themes.entry(name.to_string()).or_insert(theme);
        }
    }

    /// Returns theme names ordered with built-in palettes first, followed by custom user themes.
    pub fn theme_names(&self) -> Vec<&str> {
        let built_in = ThemeRegistry::builtins().map(|(name, _)| name);
        let own = self.themes.keys().map(String::as_str).filter(|name| !built_in.contains(name));
        built_in.into_iter().chain(own).collect()
    }

    fn add_later_panels(&mut self) {
        if self.panels.is_empty() {
            return;
        }
        for (name, since) in LATER_PANELS {
            if since > self.panels_version && !self.panels.iter().any(|p| p.eq_ignore_ascii_case(name)) {
                self.panels = with_panel(&self.panels, name);
            }
        }
    }

    /// Returns the active theme, falling back to `glass` if missing.
    pub fn active_theme(&self) -> &Theme {
        self.themes
            .get(&self.theme)
            .or_else(|| self.themes.get("glass"))
            .expect("built-in glass theme is always present")
    }
}

/// Structured TOML parse error carrying an optional 1-based line number.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigError {
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(l) => write!(f, "config.toml line {l}: {}", self.message),
            None => write!(f, "config.toml: {}", self.message),
        }
    }
}

/// Parses TOML config text, populating defaults, themes, Windows accent, and panel migrations.
pub fn parse(text: &str) -> Result<Config, ConfigError> {
    let mut cfg: Config = toml::from_str(text).map_err(|err| ConfigError {
        line: err.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1),
        message: err.message().to_string(),
    })?;
    cfg.add_builtin_themes();
    accent::apply(&mut cfg, text);
    if let Some(percent) = cfg.island.opacity {
        cfg.themes = cfg.themes.iter().map(|(name, t)| (name.clone(), t.with_opacity(percent))).collect();
    }
    cfg.add_later_panels();
    if !cfg.widgets.place.trim().is_empty() && !text.contains("auto_location") {
        cfg.widgets.auto_location = false;
    }
    Ok(cfg)
}

/// Returns `<exe dir>\data` (or the Store local folder when packaged), creating it if missing.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = crate::store::folder() {
        return dir;
    }
    let beside = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("data")));
    let dir = beside.unwrap_or_else(|| PathBuf::from("data"));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Returns the full path to `config.toml`.
pub fn config_path() -> PathBuf {
    data_dir().join("config.toml")
}

pub const CONFIG_VERSION: u32 = 2;

/// Migrates `path` to `CONFIG_VERSION`, keeping `snow = true` for existing configs without explicit keys.
pub fn migrate_snow_at(path: &std::path::Path) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let Ok(table) = text.parse::<toml::Table>() else { return };
    if table.get("config_version").and_then(|v| v.as_integer()).unwrap_or(0) >= i64::from(CONFIG_VERSION) {
        return;
    }
    let mut next = text.clone();
    if !text.trim().is_empty() {
        let has_snow = |sec: &str| table.get(sec).and_then(|v| v.as_table()).is_some_and(|t| t.contains_key("snow"));
        if !has_snow("island") {
            next = crate::settings::edit::set_value(&next, "island", "snow", "true");
        }
        if !has_snow("taskbar") {
            next = crate::settings::edit::set_value(&next, "taskbar", "snow", "true");
        }
    }
    next = crate::settings::edit::set_value(&next, "", "config_version", &CONFIG_VERSION.to_string());
    let _ = std::fs::write(path, next);
}

/// Preserves `snow = true` for existing `config.toml` files created before snow defaulted to `false`.
pub fn migrate_existing_snow_defaults() {
    migrate_snow_at(&config_path());
}

/// Marks a brand-new install at `CONFIG_VERSION` so future launches keep `snow = false` by default.
pub fn stamp_new_install_version() {
    let _ = crate::settings::edit::save_key("", "config_version", &CONFIG_VERSION.to_string());
}

/// Holds the active `Config` and preserves the last valid configuration if a reload fails.
pub struct ConfigHolder {
    pub current: Config,
}

impl ConfigHolder {
    /// Parses `text` and replaces `current` only if parsing succeeds.
    pub fn reload(&mut self, text: &str) -> Result<(), ConfigError> {
        self.current = parse(text)?;
        Ok(())
    }
}
