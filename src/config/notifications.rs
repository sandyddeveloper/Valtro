//! Notification mirroring, Option B glass toast cards, auto-dismiss timing, and history config.

use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NotificationsCfg {
    pub enabled: bool,
    pub muted_apps: Vec<String>,
    pub without_banners: bool,
    /// Suppress native Windows 10/11 toast banners (with automatic backup & restore).
    pub replace_windows_banners: bool,
    /// Show Valtro's Option B floating glass corner toast cards.
    pub custom_toasts: bool,
    /// Seconds each toast stays visible before auto-dismissing (0 = stay until dismissed).
    pub duration_sec: u32,
    /// Maximum stacked corner toast cards visible at once (1..=4).
    pub max_visible: usize,
    /// Display hero/banner preview images when a notification provides one.
    pub show_images: bool,
    /// Pause transient toast cards while a fullscreen app or game holds the screen.
    pub pause_in_fullscreen: bool,
    /// Persist arrived notifications into `notif_history.json`.
    pub keep_history: bool,
    /// Maximum history items retained before oldest entries are pruned (25..=300).
    pub max_history: usize,
}

impl Default for NotificationsCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            muted_apps: Vec::new(),
            without_banners: false,
            replace_windows_banners: true,
            custom_toasts: true,
            duration_sec: 5,
            max_visible: 3,
            show_images: true,
            pause_in_fullscreen: true,
            keep_history: true,
            max_history: 100,
        }
    }
}

impl NotificationsCfg {
    /// Clamped auto-dismiss timeout in milliseconds (`None` when sticky / `duration_sec == 0`).
    pub fn duration_ms(&self) -> Option<u64> {
        let s = self.duration_sec.min(30);
        (s > 0).then_some(u64::from(s) * 1000)
    }

    pub fn clamped_visible(&self) -> usize {
        self.max_visible.clamp(1, 4)
    }

    pub fn clamped_history(&self) -> usize {
        self.max_history.clamp(25, 300)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_use_five_second_auto_dismiss_and_history() {
        let c = NotificationsCfg::default();
        assert!(c.custom_toasts);
        assert!(c.keep_history);
        assert!(c.show_images);
        assert!(c.pause_in_fullscreen);
        assert!(c.replace_windows_banners);
        assert_eq!(c.duration_sec, 5);
        assert_eq!(c.duration_ms(), Some(5000));
        assert_eq!(c.clamped_visible(), 3);
        assert_eq!(c.clamped_history(), 100);
    }

    #[test]
    fn legacy_toml_reads_new_defaults() {
        let cfg = crate::config::parse("[notifications]\nenabled = true\nwithout_banners = true\n").unwrap();
        assert!(cfg.notifications.without_banners);
        assert!(cfg.notifications.custom_toasts);
        assert_eq!(cfg.notifications.duration_sec, 5);
        let sticky = NotificationsCfg { duration_sec: 0, ..Default::default() };
        assert_eq!(sticky.duration_ms(), None);
    }
}
